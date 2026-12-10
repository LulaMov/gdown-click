use gdown_core::{JobStatus, Snapshot};
use std::sync::Mutex;
use tauri::{
    menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};

pub const MAIN_TRAY_ID: &str = "main-tray";
pub const MENU_NEW_DOWNLOAD: &str = "menu-new-download";
pub const MENU_PASTE_LINK: &str = "menu-paste-link";
pub const MENU_SETTINGS: &str = "menu-settings";
pub const TRAY_STATUS: &str = "tray-status";
pub const TRAY_OPEN: &str = "tray-open";
pub const TRAY_PASTE: &str = "tray-paste";
pub const TRAY_NEW: &str = "tray-new";
pub const TRAY_QUIT: &str = "tray-quit";

pub struct TrayController {
    status_item: Mutex<Option<MenuItem<Wry>>>,
}

impl Default for TrayController {
    fn default() -> Self {
        Self {
            status_item: Mutex::new(None),
        }
    }
}

fn is_pt(lang: &str) -> bool {
    lang == "pt"
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn build_app_menu(app: &AppHandle, lang: &str) -> tauri::Result<Menu<Wry>> {
    let pt = is_pt(lang);

    #[cfg(target_os = "macos")]
    let app_submenu = Submenu::with_items(
        app,
        "gdown-click",
        true,
        &[
            &PredefinedMenuItem::about(
                app,
                Some(if pt {
                    "Sobre o gdown-click"
                } else {
                    "About gdown-click"
                }),
                Some(AboutMetadata::default()),
            )?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(
                app,
                MENU_SETTINGS,
                if pt { "Ajustes…" } else { "Settings…" },
                true,
                Some("CmdOrCtrl+,"),
            )?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;

    let file_submenu = Submenu::with_items(
        app,
        if pt { "Arquivo" } else { "File" },
        true,
        &[
            &MenuItem::with_id(
                app,
                MENU_NEW_DOWNLOAD,
                if pt {
                    "Novo Download…"
                } else {
                    "New Download…"
                },
                true,
                Some("CmdOrCtrl+N"),
            )?,
            &MenuItem::with_id(
                app,
                MENU_PASTE_LINK,
                if pt {
                    "Colar Link da Área de Transferência"
                } else {
                    "Paste Link from Clipboard"
                },
                true,
                Some("CmdOrCtrl+Shift+V"),
            )?,
            &PredefinedMenuItem::separator(app)?,
            #[cfg(not(target_os = "macos"))]
            &MenuItem::with_id(
                app,
                MENU_SETTINGS,
                if pt { "Ajustes…" } else { "Settings…" },
                true,
                Some("CmdOrCtrl+,"),
            )?,
            #[cfg(not(target_os = "macos"))]
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;

    let edit_submenu = Submenu::with_items(
        app,
        if pt { "Editar" } else { "Edit" },
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;

    let window_submenu = Submenu::with_items(
        app,
        if pt { "Janela" } else { "Window" },
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;

    #[cfg(target_os = "macos")]
    {
        Menu::with_items(
            app,
            &[&app_submenu, &file_submenu, &edit_submenu, &window_submenu],
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        Menu::with_items(app, &[&file_submenu, &edit_submenu, &window_submenu])
    }
}

fn format_status(snap: &Snapshot, lang: &str) -> (String, String, Option<String>) {
    let pt = is_pt(lang);
    let active = snap
        .jobs
        .iter()
        .find(|j| j.job.status == JobStatus::Running)
        .or_else(|| {
            snap.jobs
                .iter()
                .find(|j| j.job.status == JobStatus::Waiting)
        })
        .or_else(|| {
            snap.jobs
                .iter()
                .find(|j| j.job.status == JobStatus::Paused)
        })
        .or_else(|| {
            snap.jobs
                .iter()
                .find(|j| j.job.status == JobStatus::Queued)
        });

    if let Some(jv) = active {
        let j = &jv.job;
        let short_name: String = j.name.chars().take(28).collect();
        match j.status {
            JobStatus::Running => {
                let speed = j
                    .speed
                    .as_deref()
                    .map(|s| format!(" · {s}"))
                    .unwrap_or_default();
                let status = format!("{short_name} — {:.0}%{speed}", j.percent);
                let tip = format!("gdown-click: {} ({:.0}%)", j.name, j.percent);
                let title = Some(format!("{:.0}%", j.percent));
                (status, tip, title)
            }
            JobStatus::Waiting => {
                let lbl = if pt { "Reconectando" } else { "Reconnecting" };
                (
                    format!("{short_name} — {lbl}"),
                    format!("gdown-click: {} ({lbl})", j.name),
                    None,
                )
            }
            JobStatus::Paused => {
                let lbl = if pt { "Pausado" } else { "Paused" };
                (
                    format!("{short_name} — {lbl}"),
                    format!("gdown-click: {} ({lbl})", j.name),
                    None,
                )
            }
            JobStatus::Queued => {
                let lbl = if pt { "Na fila" } else { "Queued" };
                (
                    format!("{short_name} — {lbl}"),
                    format!("gdown-click: {} ({lbl})", j.name),
                    None,
                )
            }
            _ => unreachable!(),
        }
    } else {
        let idle = if pt {
            "Nenhum download ativo"
        } else {
            "No active downloads"
        };
        (idle.to_string(), "gdown-click".to_string(), None)
    }
}

fn build_tray_menu(
    app: &AppHandle,
    lang: &str,
    status_text: &str,
) -> tauri::Result<(Menu<Wry>, MenuItem<Wry>)> {
    let pt = is_pt(lang);
    let status_item = MenuItem::with_id(app, TRAY_STATUS, status_text, false, None::<&str>)?;
    let open_item = MenuItem::with_id(
        app,
        TRAY_OPEN,
        if pt {
            "Abrir gdown-click"
        } else {
            "Open gdown-click"
        },
        true,
        None::<&str>,
    )?;
    let paste_item = MenuItem::with_id(
        app,
        TRAY_PASTE,
        if pt {
            "Colar Link da Área de Transferência"
        } else {
            "Paste Link from Clipboard"
        },
        true,
        None::<&str>,
    )?;
    let new_item = MenuItem::with_id(
        app,
        TRAY_NEW,
        if pt {
            "Novo Download…"
        } else {
            "New Download…"
        },
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(
        app,
        TRAY_QUIT,
        if pt { "Sair" } else { "Quit" },
        true,
        None::<&str>,
    )?;

    let menu = Menu::with_items(
        app,
        &[
            &status_item,
            &PredefinedMenuItem::separator(app)?,
            &open_item,
            &paste_item,
            &new_item,
            &PredefinedMenuItem::separator(app)?,
            &quit_item,
        ],
    )?;
    Ok((menu, status_item))
}

pub fn setup_tray(app: &AppHandle, lang: &str, snap: &Snapshot) -> tauri::Result<()> {
    let (status_text, tooltip, title) = format_status(snap, lang);
    let (menu, status_item) = build_tray_menu(app, lang, &status_text)?;

    if let Some(ctrl) = app.try_state::<TrayController>() {
        *ctrl.status_item.lock().unwrap() = Some(status_item);
    }

    let mut builder = TrayIconBuilder::with_id(MAIN_TRAY_ID)
        .menu(&menu)
        .tooltip(&tooltip)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let tray = builder.build(app)?;
    #[cfg(target_os = "macos")]
    let _ = tray.set_title(title.as_deref());
    #[cfg(not(target_os = "macos"))]
    let _ = title;

    Ok(())
}

pub fn update_tray_from_snapshot(app: &AppHandle, snap: &Snapshot, lang: &str) {
    let (status_text, tooltip, title) = format_status(snap, lang);
    if let Some(ctrl) = app.try_state::<TrayController>() {
        if let Some(ref item) = *ctrl.status_item.lock().unwrap() {
            let _ = item.set_text(&status_text);
        }
    }
    if let Some(tray) = app.tray_by_id(MAIN_TRAY_ID) {
        let _ = tray.set_tooltip(Some(&tooltip));
        #[cfg(target_os = "macos")]
        let _ = tray.set_title(title.as_deref());
        #[cfg(not(target_os = "macos"))]
        let _ = title;
    }
}

pub fn refresh_language(app: &AppHandle, lang: &str, snap: &Snapshot) -> tauri::Result<()> {
    let app_menu = build_app_menu(app, lang)?;
    app.set_menu(app_menu)?;

    let (status_text, tooltip, title) = format_status(snap, lang);
    let (tray_menu, status_item) = build_tray_menu(app, lang, &status_text)?;
    if let Some(ctrl) = app.try_state::<TrayController>() {
        *ctrl.status_item.lock().unwrap() = Some(status_item);
    }
    if let Some(tray) = app.tray_by_id(MAIN_TRAY_ID) {
        tray.set_menu(Some(tray_menu))?;
        let _ = tray.set_tooltip(Some(&tooltip));
        #[cfg(target_os = "macos")]
        let _ = tray.set_title(title.as_deref());
        #[cfg(not(target_os = "macos"))]
        let _ = title;
    }
    Ok(())
}
