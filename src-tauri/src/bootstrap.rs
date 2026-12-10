//! Bootstrap do ambiente: cria o venv do gdown no primeiro uso e registra o host nativo.
//!
//! O trabalho pesado está em `gdown_core::app_setup` (testável, sem Tauri); aqui só ligamos isso
//! ao app: estado compartilhado, eventos de progresso para a UI e comandos.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use gdown_core::app_setup::{self, Phase};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, Default)]
pub struct SetupStatus {
    pub ready: bool,
    pub running: bool,
    /// `checking` | `creating-venv` | `installing` | `verifying` | `registering` | `done` | `error`
    pub phase: String,
    pub lines: Vec<String>,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    pub gdown: Option<String>,
    pub version: Option<String>,
    pub venv: String,
}

#[derive(Default)]
pub struct SetupController {
    pub status: Mutex<SetupStatus>,
}

const MAX_LINES: usize = 200;

fn push_line(status: &mut SetupStatus, phase: Phase, line: &str) {
    status.phase = phase.as_str().to_string();
    if status.lines.len() >= MAX_LINES {
        status.lines.remove(0);
    }
    status.lines.push(line.to_string());
}

/// `Contents/Resources` do bundle (é onde ficam `python/` e `wheels/`).
pub fn resources_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().resource_dir().ok()
}

/// `gdown-click-host` fica ao lado do executável principal.
pub fn host_binary() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let candidate = exe.parent()?.join("gdown-click-host");
    candidate.is_file().then_some(candidate)
}

pub fn extension_id() -> String {
    std::env::var("GDOWN_CLICK_EXTENSION_ID")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| app_setup::DEFAULT_EXTENSION_ID.to_string())
}

pub fn current(app: &AppHandle) -> SetupStatus {
    app.state::<SetupController>()
        .status
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

fn emit(app: &AppHandle) {
    let status = current(app);
    let _ = app.emit("setup-update", &status);
}

/// Roda o setup (idempotente). `force` recria o venv do zero — só é seguro sem jobs ativos.
pub fn run(app: &AppHandle, force: bool) -> SetupStatus {
    let controller = app.state::<SetupController>();
    {
        let mut st = match controller.status.lock() {
            Ok(s) => s,
            Err(_) => return current(app),
        };
        if st.running {
            return st.clone();
        }
        st.running = true;
        st.error = None;
        st.warnings.clear();
        st.lines.clear();
        st.phase = Phase::Checking.as_str().to_string();
        st.venv = app_setup::default_venv_dir().to_string_lossy().into_owned();
    }
    emit(app);

    let venv_dir = app_setup::default_venv_dir();
    let resources = resources_dir(app);
    let host = host_binary();
    let ext_id = extension_id();

    if force {
        let _ = fs::remove_dir_all(&venv_dir);
    }

    let outcome = match resources {
        Some(resources) => {
            let mut log = |phase: Phase, line: &str| {
                if let Ok(mut st) = controller.status.lock() {
                    push_line(&mut st, phase, line);
                }
                emit(app);
            };
            app_setup::run(&venv_dir, &resources, host.as_deref(), &ext_id, &mut log)
                .map_err(|e| e.to_string())
        }
        None => Err("não encontrei os recursos do app (Contents/Resources)".to_string()),
    };

    let mut st = controller.status.lock().unwrap();
    st.running = false;
    st.venv = venv_dir.to_string_lossy().into_owned();
    match outcome {
        Ok(report) => {
            st.ready = true;
            st.phase = Phase::Done.as_str().to_string();
            st.gdown = Some(report.gdown);
            st.version = report.version;
            st.warnings = report.warnings;
            if report.installed_now {
                push_line(&mut st, Phase::Done, "gdown instalado agora");
            }
        }
        Err(err) => {
            st.ready = false;
            st.phase = "error".to_string();
            st.error = Some(err);
        }
    }
    let snapshot = st.clone();
    drop(st);
    let _ = app.emit("setup-update", &snapshot);
    snapshot
}

/// Dispara o setup em background (chamado no boot e no botão "tentar de novo").
pub fn spawn(app: AppHandle, force: bool) {
    tauri::async_runtime::spawn_blocking(move || {
        run(&app, force);
    });
}
