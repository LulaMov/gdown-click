//! macOS privacy checks used by Settings → Permissions.
//!
//! Why this exists: reading cookies out of another app means opening that app's profile
//! folder under `~/Library/Application Support/<Browser>`. macOS (TCC) gates this with two
//! services:
//!
//! * `kTCCServiceSystemPolicyAppData` — the "would like to access data from other apps"
//!   consent dialog, raised the first time a process touches another app's container;
//! * `kTCCServiceSystemPolicyAllFiles` — Full Disk Access, which bypasses every file gate.
//!
//! There is no public API to *request* either one, so the app can only probe what it can
//! read and send the user to the right System Settings pane. The probes also report which
//! browser profile holds the newest `Cookies` database, so the UI can name it explicitly
//! instead of surfacing gdown's misleading "could not find brave cookies database".

use serde::Serialize;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Accessible,
    Blocked,
    NotInstalled,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FdaStatus {
    Granted,
    Denied,
    Unknown,
    /// Not macOS: there is no Full Disk Access concept.
    NotApplicable,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserAccess {
    pub id: &'static str,
    pub name: &'static str,
    pub path: String,
    /// Can the app list the browser's data folder at all?
    pub access: Access,
    /// Profile folder that owns the newest `Cookies` database (e.g. `Profile 1`).
    pub profile: Option<String>,
    /// Location of the freshest cookie database found for this browser.
    pub cookies_db: Option<String>,
    /// Can the app read that database?
    pub cookies_db_access: Access,
}

impl BrowserAccess {
    /// True when this browser is installed and its cookies are readable.
    #[allow(dead_code)]
    pub fn usable(&self) -> bool {
        self.access == Access::Accessible && self.cookies_db_access == Access::Accessible
    }
}

/// Classifies a directory by trying to read it.
pub fn probe_dir(path: &Path) -> Access {
    match std::fs::read_dir(path) {
        Ok(_) => Access::Accessible,
        Err(err) => classify(&err),
    }
}

/// Classifies a file by trying to open it for reading.
pub fn probe_file(path: &Path) -> Access {
    match std::fs::File::open(path) {
        Ok(_) => Access::Accessible,
        Err(err) => classify(&err),
    }
}

fn classify(err: &std::io::Error) -> Access {
    match err.kind() {
        ErrorKind::NotFound => Access::NotInstalled,
        // std folds EPERM (TCC "Operation not permitted") and EACCES into PermissionDenied
        ErrorKind::PermissionDenied => Access::Blocked,
        _ => Access::Unknown,
    }
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| "/".into())
}

/// Browsers offered in "Use cookies from", with the folder where profile/cookies live.
pub fn browser_paths() -> Vec<(&'static str, &'static str, PathBuf)> {
    let home = home();
    #[cfg(target_os = "macos")]
    {
        vec![
            (
                "brave",
                "Brave",
                home.join("Library/Application Support/BraveSoftware/Brave-Browser"),
            ),
            (
                "chrome",
                "Google Chrome",
                home.join("Library/Application Support/Google/Chrome"),
            ),
            (
                "firefox",
                "Firefox",
                home.join("Library/Application Support/Firefox"),
            ),
            (
                "safari",
                "Safari",
                home.join("Library/Containers/com.apple.Safari/Data/Library/Cookies"),
            ),
        ]
    }
    #[cfg(target_os = "linux")]
    {
        let config = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
        vec![
            (
                "brave",
                "Brave",
                config.join("BraveSoftware/Brave-Browser"),
            ),
            ("chrome", "Google Chrome", config.join("google-chrome")),
            ("chromium", "Chromium", config.join("chromium")),
            ("firefox", "Firefox", home.join(".mozilla/firefox")),
        ]
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = home;
        Vec::new()
    }
}

/// Newest `Cookies` SQLite file directly inside `root` or one level below (per profile).
fn newest_chromium_cookies(root: &Path) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;

    let mut consider = |dir: &Path| {
        let candidate = dir.join("Cookies");
        let Ok(meta) = fs::metadata(&candidate) else {
            return;
        };
        if !meta.is_file() {
            return;
        }
        let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        if best
            .as_ref()
            .map(|(current, _)| modified > *current)
            .unwrap_or(true)
        {
            best = Some((modified, candidate));
        }
    };

    consider(root);
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                consider(&path);
            }
        }
    }
    best.map(|(_, path)| path)
}

fn browser_cookies_db(id: &str, root: &Path) -> Option<PathBuf> {
    if id == "safari" {
        let binary = root.join("Cookies.binarycookies");
        return binary.is_file().then_some(binary);
    }
    if id == "firefox" {
        // Firefox keeps one cookies.sqlite per profile folder.
        let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                let candidate = entry.path().join("cookies.sqlite");
                let Ok(meta) = fs::metadata(&candidate) else {
                    continue;
                };
                let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                if best
                    .as_ref()
                    .map(|(current, _)| modified > *current)
                    .unwrap_or(true)
                {
                    best = Some((modified, candidate));
                }
            }
        }
        return best.map(|(_, path)| path);
    }
    newest_chromium_cookies(root)
}

pub fn probe_browsers() -> Vec<BrowserAccess> {
    browser_paths()
        .into_iter()
        .map(|(id, name, path)| {
            let access = probe_dir(&path);
            let db = if access == Access::Accessible {
                browser_cookies_db(id, &path)
            } else {
                None
            };
            let cookies_db_access = match &db {
                Some(file) => probe_file(file),
                None if access == Access::Blocked || access == Access::NotInstalled => access,
                None => Access::Unknown,
            };
            let profile = db.as_ref().and_then(|db| {
                let parent = db.parent()?;
                let folder = parent.file_name()?.to_string_lossy().into_owned();
                if parent == path {
                    None
                } else {
                    Some(folder)
                }
            });
            BrowserAccess {
                id,
                name,
                path: path.to_string_lossy().into_owned(),
                access,
                profile,
                cookies_db: db.map(|p| p.to_string_lossy().into_owned()),
                cookies_db_access,
            }
        })
        .collect()
}

/// Folders/files that are readable **only** with Full Disk Access.
fn fda_probes() -> Vec<Access> {
    let home = home();
    vec![
        probe_file(&home.join("Library/Application Support/com.apple.TCC/TCC.db")),
        probe_dir(&home.join("Library/Safari")),
        probe_dir(&home.join("Library/Mail")),
    ]
}

/// A single blocked probe means the app lacks Full Disk Access; anything readable proves it has.
pub fn decide_fda(generic: &[Access], browsers: &[BrowserAccess]) -> FdaStatus {
    let mut readable = false;
    for access in generic {
        match access {
            Access::Blocked => return FdaStatus::Denied,
            Access::Accessible => readable = true,
            _ => {}
        }
    }
    for browser in browsers {
        if browser.access == Access::Blocked || browser.cookies_db_access == Access::Blocked {
            return FdaStatus::Denied;
        }
        if browser.cookies_db_access == Access::Accessible {
            readable = true;
        }
    }
    if readable {
        FdaStatus::Granted
    } else {
        FdaStatus::Unknown
    }
}

pub fn full_disk_access(browsers: &[BrowserAccess]) -> FdaStatus {
    if !cfg!(target_os = "macos") {
        return FdaStatus::NotApplicable;
    }
    decide_fda(&fda_probes(), browsers)
}

/// Path of the running `.app` bundle (what the user must enable in System Settings).
pub fn app_bundle_path() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .find(|p| p.extension().map(|e| e == "app").unwrap_or(false))
        .map(|p| p.to_string_lossy().into_owned())
}

pub const FDA_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";
/// "App Data" section (macOS 14+) inside Privacy & Security → Files & Folders.
pub const APP_DATA_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AppContainer";
pub const FILES_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders";
pub const NOTIFICATION_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.Notifications-Settings.extension";

pub fn settings_url(pane: &str) -> Option<&'static str> {
    match pane {
        "fda" | "full_disk_access" => Some(FDA_SETTINGS_URL),
        "app_data" => Some(APP_DATA_SETTINGS_URL),
        "files" => Some(FILES_SETTINGS_URL),
        "notifications" => Some(NOTIFICATION_SETTINGS_URL),
        _ => None,
    }
}

pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("open")
            .arg(url)
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`open {url}` exited with {status}"))
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = url;
        Err("system settings shortcuts are only available on macOS".to_string())
    }
}

/// Shows the running `.app` in Finder so the user can drag it into a privacy list.
pub fn reveal_app_bundle() -> Result<(), String> {
    let Some(bundle) = app_bundle_path() else {
        return Err("the app is not running from a .app bundle".to_string());
    };
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("open")
            .args(["-R", &bundle])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`open -R {bundle}` exited with {status}"))
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = bundle;
        Err("Finder reveal is only available on macOS".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn browser(access: Access) -> BrowserAccess {
        BrowserAccess {
            id: "brave",
            name: "Brave",
            path: String::new(),
            access,
            profile: None,
            cookies_db: None,
            cookies_db_access: Access::Unknown,
        }
    }

    #[test]
    fn classifies_missing_and_readable_dirs() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(probe_dir(tmp.path()), Access::Accessible);
        assert_eq!(probe_dir(&tmp.path().join("nope")), Access::NotInstalled);
    }

    #[cfg(unix)]
    #[test]
    fn classifies_permission_denied_as_blocked() {
        use std::os::unix::fs::PermissionsExt;
        // root bypasses permission bits, so the assertion would be meaningless
        if unsafe { geteuid() } == 0 {
            return;
        }
        let tmp = TempDir::new().unwrap();
        let locked = tmp.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let res = probe_dir(&locked);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(res, Access::Blocked);
    }

    #[cfg(unix)]
    unsafe fn geteuid() -> u32 {
        extern "C" {
            fn geteuid() -> u32;
        }
        geteuid()
    }

    #[test]
    fn finds_browser_cookies_db_inside_a_profile() {
        let tmp = TempDir::new().unwrap();
        let profile = tmp.path().join("Profile 1");
        fs::create_dir(&profile).unwrap();
        fs::write(profile.join("Cookies"), b"sqlite").unwrap();
        assert_eq!(
            browser_cookies_db("brave", tmp.path()),
            Some(profile.join("Cookies"))
        );
    }

    #[test]
    fn any_blocked_probe_means_blocked() {
        let generic = [Access::NotInstalled, Access::Blocked, Access::Accessible];
        assert_eq!(decide_fda(&generic, &[]), FdaStatus::Denied);
    }

    #[test]
    fn blocked_browser_folder_blocks_even_with_unknown_generic_probes() {
        let generic = [Access::NotInstalled, Access::Unknown];
        assert_eq!(
            decide_fda(&generic, &[browser(Access::Blocked)]),
            FdaStatus::Denied
        );
    }

    #[test]
    fn accessible_probe_is_enough_and_nothing_readable_is_unknown() {
        assert_eq!(
            decide_fda(&[Access::Accessible], &[browser(Access::NotInstalled)]),
            FdaStatus::Granted
        );
        assert_eq!(
            decide_fda(&[Access::NotInstalled], &[browser(Access::NotInstalled)]),
            FdaStatus::Unknown
        );
    }

    #[test]
    fn settings_pane_aliases() {
        assert_eq!(settings_url("fda"), Some(FDA_SETTINGS_URL));
        assert_eq!(settings_url("app_data"), Some(APP_DATA_SETTINGS_URL));
        assert!(settings_url("nope").is_none());
    }
}