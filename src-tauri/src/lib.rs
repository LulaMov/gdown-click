mod bootstrap;
mod bridge;
mod commands;
mod notifications;
mod permissions;
mod tray;

use gdown_core::{JobStatus, Snapshot};
use std::collections::HashMap;

use commands::AppState;
use gdown_core::{AppPaths, JobManager};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, RunEvent};

/// One system notification per job when it reaches a terminal state.
///
/// The manager emits a snapshot on every progress tick, so transitions are detected against
/// the previous status map instead of trusting a single snapshot.
fn notify_transitions(snap: &Snapshot, lang: &str, seen: &mut HashMap<String, JobStatus>) {
    for view in &snap.jobs {
        let job = &view.job;
        let previous = seen.get(&job.id).copied();
        let current = job.status;
        let became_terminal =
            previous.map(|status| status.is_active()).unwrap_or(false) && current.is_terminal();
        if became_terminal && snap.config.notifications {
            let title = match current {
                JobStatus::Done if lang == "pt" => "Download concluído",
                JobStatus::Done => "Download finished",
                JobStatus::Error if lang == "pt" => "Download falhou",
                JobStatus::Error => "Download failed",
                _ => "gdown-click",
            };
            let body = match current {
                JobStatus::Done => format!("{} → {}", job.name, job.dest),
                JobStatus::Error => {
                    let detail = job.error.as_deref().unwrap_or(if lang == "pt" {
                        "erro desconhecido"
                    } else {
                        "unknown error"
                    });
                    let short: String = detail.chars().take(180).collect();
                    format!("{} — {}", job.name, short)
                }
                _ => continue,
            };
            notifications::send(title, &body);
        }
        seen.insert(job.id.clone(), current);
    }
    seen.retain(|id, _| snap.jobs.iter().any(|v| &v.job.id == id));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .manage(tray::TrayController::default())
        .manage(bootstrap::SetupController::default())
        .setup(|app| {
            let paths = AppPaths::resolve(None);
            let mgr = tauri::async_runtime::block_on(async { JobManager::new(paths, None) });

            let initial_snap = mgr.snapshot();
            let port = initial_snap.config.port;
            let initial_lang = "en".to_string();

            app.manage(AppState {
                mgr: Arc::clone(&mgr),
                lang: Mutex::new(initial_lang.clone()),
            });

            if let Some(window) = app.get_webview_window("main") {
                #[cfg(target_os = "macos")]
                {
                    let _ = window_vibrancy::apply_vibrancy(
                        &window,
                        window_vibrancy::NSVisualEffectMaterial::Sidebar,
                        None,
                        None,
                    );
                }
                let _ = window;
            }

            let app_menu = tray::build_app_menu(app.handle(), &initial_lang)?;
            app.set_menu(app_menu)?;
            tray::setup_tray(app.handle(), &initial_lang, &initial_snap)?;

            let handle_for_menu = app.handle().clone();
            app.on_menu_event(move |_app, event| {
                let id = event.id().as_ref();
                match id {
                    tray::MENU_NEW_DOWNLOAD | tray::TRAY_NEW => {
                        tray::show_main_window(&handle_for_menu);
                        let _ = handle_for_menu.emit("menu-new-download", ());
                    }
                    tray::MENU_PASTE_LINK | tray::TRAY_PASTE => {
                        tray::show_main_window(&handle_for_menu);
                        let _ = handle_for_menu.emit("menu-paste-link", ());
                    }
                    tray::MENU_SETTINGS => {
                        tray::show_main_window(&handle_for_menu);
                        let _ = handle_for_menu.emit("menu-open-settings", ());
                    }
                    tray::TRAY_OPEN => {
                        tray::show_main_window(&handle_for_menu);
                    }
                    tray::TRAY_QUIT => {
                        handle_for_menu.exit(0);
                    }
                    _ => {}
                }
            });

            // Primeiro uso: cria o venv do gdown a partir do runtime embutido (idempotente).
            // Roda em background; a UI acompanha por `setup-update` / `setup_status`.
            {
                let handle_for_setup = app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    bootstrap::run(&handle_for_setup, false);
                });
            }

            // Spawn local HTTP bridge for gdown-click-host / browser extension
            let handle_for_bridge = app.handle().clone();
            let mgr_for_bridge = Arc::clone(&mgr);
            let on_request: bridge::RequestCallback = Arc::new(move |req, focus| {
                if focus {
                    tray::show_main_window(&handle_for_bridge);
                }
                let _ = handle_for_bridge.emit("extension-request", req);
            });
            let router = bridge::build_router(mgr_for_bridge, on_request);
            tauri::async_runtime::spawn(async move {
                bridge::serve(port, router).await;
            });

            // Forward live state snapshots from JobManager to frontend + tray
            let handle_for_events = app.handle().clone();
            let mut rx = mgr.subscribe();
            // Seed with the current statuses so old, already-finished jobs never notify.
            let mut seen: HashMap<String, JobStatus> = initial_snap
                .jobs
                .iter()
                .map(|view| (view.job.id.clone(), view.job.status))
                .collect();
            tauri::async_runtime::spawn(async move {
                loop {
                    match rx.recv().await {
                        Ok(snap) => {
                            let lang = handle_for_events
                                .try_state::<AppState>()
                                .map(|st| st.lang.lock().unwrap().clone())
                                .unwrap_or_else(|| "en".to_string());
                            notify_transitions(&snap, &lang, &mut seen);
                            tray::update_tray_from_snapshot(&handle_for_events, &snap, &lang);
                            let _ = handle_for_events.emit("state-updated", &snap);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            if let Some(st) = handle_for_events.try_state::<AppState>() {
                                let snap = st.mgr.snapshot();
                                let lang = st.lang.lock().unwrap().clone();
                                notify_transitions(&snap, &lang, &mut seen);
                                tray::update_tray_from_snapshot(&handle_for_events, &snap, &lang);
                                let _ = handle_for_events.emit("state-updated", &snap);
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::create_jobs,
            commands::job_action,
            commands::clear_finished,
            commands::answer_request,
            commands::get_job_log,
            commands::get_unified_log,
            commands::clear_unified_log,
            commands::update_config,
            commands::pick_folder,
            commands::open_job_folder,
            commands::open_path,
            commands::set_language,
            commands::permissions_status,
            commands::open_privacy_settings,
            commands::reveal_app_bundle,
            commands::request_notification_permission,
            commands::send_test_notification,
            commands::probe_browser_cookies,
            commands::setup_status,
            commands::run_setup,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| match event {
        RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } if label == "main" => {
            let keep_in_tray = app_handle
                .try_state::<AppState>()
                .map(|st| {
                    st.mgr.snapshot().jobs.iter().any(|v| {
                        matches!(
                            v.job.status,
                            JobStatus::Running | JobStatus::Paused | JobStatus::Waiting
                        )
                    })
                })
                .unwrap_or(false);
            if keep_in_tray {
                api.prevent_close();
                if let Some(win) = app_handle.get_webview_window("main") {
                    let _ = win.hide();
                }
            }
        }
        RunEvent::Exit => {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.mgr.shutdown();
            }
        }
        _ => {}
    });
}
