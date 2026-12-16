//! System notifications (download finished / failed).
//!
//! On macOS this talks to `UNUserNotificationCenter` directly because it is the only API that
//! reports the *real* authorization state (the generic Tauri plugin always answers "granted" on
//! desktop). `UNUserNotificationCenter` aborts the process when the executable is not inside a
//! `.app` bundle (e.g. `tauri dev`), so every entry point checks [`is_bundled`] first.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifyStatus {
    Granted,
    Denied,
    /// The user has not been asked yet: [`request`] will show the system prompt.
    NotDetermined,
    /// Running outside a `.app` bundle (`tauri dev`): the OS needs a bundle identifier.
    NeedsBundle,
    /// No native implementation for this platform yet.
    #[allow(dead_code)]
    Unsupported,
}

/// True when the running executable lives in `Something.app/Contents/MacOS/` (macOS),
/// or always true on Linux where `notify-send` does not require an app bundle.
pub fn is_bundled() -> bool {
    #[cfg(target_os = "macos")]
    {
        std::env::current_exe()
            .map(|p| {
                let s = p.to_string_lossy();
                s.contains(".app/Contents/MacOS/")
            })
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{is_bundled, NotifyStatus};
    use block2::{DynBlock, RcBlock};
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, ProtocolObject};
    use objc2::{define_class, msg_send, AnyThread};
    use objc2_foundation::{NSError, NSObject, NSObjectProtocol, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent,
        UNNotification, UNNotificationPresentationOptions, UNNotificationRequest,
        UNNotificationSettings, UNNotificationSound, UNUserNotificationCenter,
        UNUserNotificationCenterDelegate,
    };
    use std::ptr::NonNull;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use tokio::sync::oneshot;

    define_class!(
        // SAFETY: NSObject has no subclassing requirements and we add no ivars / Drop.
        #[unsafe(super(NSObject))]
        #[name = "GdownClickNotificationDelegate"]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl UNUserNotificationCenterDelegate for Delegate {
            // Without this macOS silently swallows notifications while the app is frontmost
            // (which would make the "send test" button look broken).
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &UNUserNotificationCenter,
                _notification: &UNNotification,
                completion_handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                completion_handler.call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List
                    | UNNotificationPresentationOptions::Sound,));
            }
        }
    );

    impl Delegate {
        fn new() -> Retained<Self> {
            let this = Self::alloc().set_ivars(());
            unsafe { msg_send![super(this), init] }
        }
    }

    /// The center only keeps a weak reference to its delegate, so we own it for the process life.
    struct DelegateHolder(#[allow(dead_code)] Retained<Delegate>);
    // SAFETY: the delegate is immutable, has no state and is only ever retained/released.
    unsafe impl Send for DelegateHolder {}
    unsafe impl Sync for DelegateHolder {}
    static DELEGATE: OnceLock<DelegateHolder> = OnceLock::new();

    fn ensure_delegate(center: &UNUserNotificationCenter) {
        let holder = DELEGATE.get_or_init(|| DelegateHolder(Delegate::new()));
        center.setDelegate(Some(ProtocolObject::from_ref(&*holder.0)));
    }

    fn map_status(st: UNAuthorizationStatus) -> NotifyStatus {
        if st == UNAuthorizationStatus::NotDetermined {
            NotifyStatus::NotDetermined
        } else if st == UNAuthorizationStatus::Denied {
            NotifyStatus::Denied
        } else {
            // Authorized, Provisional, Ephemeral
            NotifyStatus::Granted
        }
    }

    pub async fn status() -> NotifyStatus {
        if !is_bundled() {
            return NotifyStatus::NeedsBundle;
        }
        // ObjC objects are !Send: keep them inside this block so none lives across the await.
        let rx = {
            let (tx, rx) = oneshot::channel::<UNAuthorizationStatus>();
            let tx = Mutex::new(Some(tx));
            let block = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
                let st = unsafe { settings.as_ref() }.authorizationStatus();
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(st);
                }
            });
            let center = UNUserNotificationCenter::currentNotificationCenter();
            ensure_delegate(&center);
            center.getNotificationSettingsWithCompletionHandler(&block);
            rx
        };
        match tokio::time::timeout(Duration::from_secs(5), rx).await {
            Ok(Ok(st)) => map_status(st),
            _ => NotifyStatus::NotDetermined,
        }
    }

    /// Shows the system permission prompt (only the first time), then reports the final state.
    pub async fn request() -> NotifyStatus {
        if !is_bundled() {
            return NotifyStatus::NeedsBundle;
        }
        let rx = {
            let (tx, rx) = oneshot::channel::<bool>();
            let tx = Mutex::new(Some(tx));
            let block = RcBlock::new(move |granted: Bool, _err: *mut NSError| {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(granted.as_bool());
                }
            });
            let center = UNUserNotificationCenter::currentNotificationCenter();
            ensure_delegate(&center);
            center.requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                &block,
            );
            rx
        };
        // the user may take a while to answer the system dialog
        let _ = tokio::time::timeout(Duration::from_secs(120), rx).await;
        status().await
    }

    pub fn send(title: &str, body: &str) {
        if !is_bundled() {
            return;
        }
        let center = UNUserNotificationCenter::currentNotificationCenter();
        ensure_delegate(&center);

        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let id = NSString::from_str(&format!("gdown-click-{nanos}"));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &id, &content, None,
        );
        center.addNotificationRequest_withCompletionHandler(&request, None);
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::NotifyStatus;
    use std::process::{Command, Stdio};

    fn has_notify_send() -> bool {
        Command::new("which")
            .arg("notify-send")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub async fn status() -> NotifyStatus {
        if has_notify_send() {
            NotifyStatus::Granted
        } else {
            NotifyStatus::Unsupported
        }
    }

    pub async fn request() -> NotifyStatus {
        status().await
    }

    pub fn send(title: &str, body: &str) {
        let _ = Command::new("notify-send")
            .args(["--app-name=gdown-click", title, body])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod imp {
    use super::NotifyStatus;

    pub async fn status() -> NotifyStatus {
        NotifyStatus::Unsupported
    }
    pub async fn request() -> NotifyStatus {
        NotifyStatus::Unsupported
    }
    pub fn send(_title: &str, _body: &str) {}
}

pub use imp::{request, send, status};
