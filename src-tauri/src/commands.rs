use crate::tray;
use crate::{bootstrap, notifications, permissions};
use gdown_core::config::expand_tilde_path;
use gdown_core::{
    ConfigPatch, Job, JobAction, JobManager, NewJobRequest, Snapshot, UnifiedLogLine,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

pub struct AppState {
    pub mgr: Arc<JobManager>,
    pub lang: Mutex<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateJobsPayload {
    pub urls: Vec<String>,
    pub dest: Option<String>,
    pub title: Option<String>,
    #[serde(default)]
    pub use_shared_cookies: bool,
    pub cookies_from_browser: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CreateJobsResult {
    pub created: Vec<String>,
    pub duplicates: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct AnswerResult {
    pub ok: bool,
    pub ignored: bool,
    pub job_id: Option<String>,
    pub duplicate: bool,
}

#[tauri::command]
pub fn get_state(state: State<'_, AppState>) -> Snapshot {
    state.mgr.snapshot()
}

#[tauri::command]
pub fn create_jobs(
    state: State<'_, AppState>,
    payload: CreateJobsPayload,
) -> Result<CreateJobsResult, String> {
    let mut created = Vec::new();
    let mut duplicates = Vec::new();
    let mut errors = Vec::new();

    for raw in payload.urls {
        let url = raw.trim();
        if url.is_empty() {
            continue;
        }
        let req = NewJobRequest {
            url: url.to_string(),
            dest: payload.dest.clone(),
            title: payload.title.clone(),
            cookies: None,
            mode: None,
            use_shared_cookies: payload.use_shared_cookies,
            cookies_from_browser: payload.cookies_from_browser.clone(),
        };
        match state.mgr.new_job(req) {
            Ok((job, dup)) => {
                if dup {
                    duplicates.push(job.id);
                } else {
                    created.push(job.id);
                }
            }
            Err(err) => {
                let preview: String = url.chars().take(60).collect();
                errors.push(format!("{preview}: {err}"));
            }
        }
    }

    if created.is_empty() && duplicates.is_empty() {
        return Err(if errors.is_empty() {
            "no links provided".to_string()
        } else {
            errors.join("; ")
        });
    }

    Ok(CreateJobsResult {
        created,
        duplicates,
        errors,
    })
}

#[tauri::command]
pub async fn job_action(
    state: State<'_, AppState>,
    job_id: String,
    action: JobAction,
) -> Result<Option<Job>, String> {
    state
        .mgr
        .action(&job_id, action)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clear_finished(state: State<'_, AppState>) -> Result<usize, String> {
    Ok(state.mgr.clear_finished().await)
}

#[tauri::command]
pub fn answer_request(
    state: State<'_, AppState>,
    id: String,
    accept: bool,
    dest: Option<String>,
) -> Result<AnswerResult, String> {
    match state
        .mgr
        .answer_pending(&id, accept, dest)
        .map_err(|e| e.to_string())?
    {
        None => Ok(AnswerResult {
            ok: true,
            ignored: true,
            job_id: None,
            duplicate: false,
        }),
        Some((job, dup)) => Ok(AnswerResult {
            ok: true,
            ignored: false,
            job_id: Some(job.id),
            duplicate: dup,
        }),
    }
}

#[tauri::command]
pub fn get_job_log(state: State<'_, AppState>, job_id: String) -> Result<String, String> {
    state
        .mgr
        .read_log_tail(&job_id, 24_000)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_unified_log(state: State<'_, AppState>) -> Vec<UnifiedLogLine> {
    state.mgr.unified_log()
}

#[tauri::command]
pub fn clear_unified_log(state: State<'_, AppState>) {
    state.mgr.clear_unified_log();
}

#[tauri::command]
pub fn update_config(state: State<'_, AppState>, patch: ConfigPatch) -> Snapshot {
    state.mgr.update_config(patch);
    state.mgr.snapshot()
}

#[tauri::command]
pub async fn pick_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    default_path: Option<String>,
) -> Result<Option<String>, String> {
    let mut builder = app.dialog().file();
    if let Some(def) = default_path {
        let p = expand_tilde_path(&def);
        if p.is_dir() {
            builder = builder.set_directory(p);
        }
    } else {
        let cfg_dest = expand_tilde_path(&state.mgr.snapshot().config.destination);
        if cfg_dest.is_dir() {
            builder = builder.set_directory(cfg_dest);
        }
    }

    let (tx, rx) = tokio::sync::oneshot::channel();
    builder.pick_folder(move |picked| {
        let _ = tx.send(picked);
    });

    let picked = rx.await.map_err(|e| e.to_string())?;
    let Some(file_path) = picked else {
        return Ok(None);
    };
    let path_str = match file_path.into_path() {
        Ok(p) => p.to_string_lossy().into_owned(),
        Err(e) => return Err(e.to_string()),
    };
    state.mgr.remember_dest(&path_str);
    Ok(Some(path_str))
}

#[tauri::command]
pub fn open_job_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), String> {
    let snap = state.mgr.snapshot();
    let jv = snap
        .jobs
        .iter()
        .find(|j| j.job.id == job_id)
        .ok_or_else(|| format!("job not found: {job_id}"))?;

    if let Some(ref resolved) = jv.job.resolved_path {
        let p = Path::new(resolved);
        if p.is_file() {
            return app
                .opener()
                .reveal_item_in_dir(p)
                .map_err(|e| e.to_string());
        }
        if p.is_dir() {
            return app
                .opener()
                .open_path(resolved, None::<&str>)
                .map_err(|e| e.to_string());
        }
    }

    let dest = &jv.job.dest;
    if Path::new(dest).exists() {
        app.opener()
            .open_path(dest, None::<&str>)
            .map_err(|e| e.to_string())
    } else {
        Err(format!("folder does not exist: {dest}"))
    }
}

#[tauri::command]
pub fn open_path(app: AppHandle, path: String) -> Result<(), String> {
    let expanded = expand_tilde_path(&path);
    if !expanded.exists() {
        return Err(format!("path does not exist: {}", expanded.display()));
    }
    app.opener()
        .open_path(expanded.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_language(
    app: AppHandle,
    state: State<'_, AppState>,
    lang: String,
) -> Result<(), String> {
    let norm = if lang.eq_ignore_ascii_case("pt") {
        "pt".to_string()
    } else {
        "en".to_string()
    };
    {
        let mut cur = state.lang.lock().unwrap();
        if *cur == norm {
            return Ok(());
        }
        *cur = norm.clone();
    }
    let snap = state.mgr.snapshot();
    tray::refresh_language(&app, &norm, &snap).map_err(|e| e.to_string())
}

/// Everything Settings → Permissions shows in one shot.
#[derive(Debug, Serialize)]
pub struct PermissionsReport {
    pub platform: String,
    /// False under `tauri dev`: macOS refuses to show notification prompts without a bundle.
    pub bundled: bool,
    pub app_bundle: Option<String>,
    pub full_disk_access: permissions::FdaStatus,
    pub browsers: Vec<permissions::BrowserAccess>,
    pub notifications: notifications::NotifyStatus,
}

#[tauri::command]
pub async fn permissions_status() -> PermissionsReport {
    let browsers = permissions::probe_browsers();
    let full_disk_access = permissions::full_disk_access(&browsers);
    let notifications = notifications::status().await;
    PermissionsReport {
        platform: std::env::consts::OS.to_string(),
        bundled: notifications::is_bundled(),
        app_bundle: permissions::app_bundle_path(),
        full_disk_access,
        browsers,
        notifications,
    }
}

/// Opens the matching macOS Privacy & Security pane ("fda", "app_data", "files", "notifications").
#[tauri::command]
pub fn open_privacy_settings(pane: String) -> Result<(), String> {
    let url = permissions::settings_url(pane.trim())
        .ok_or_else(|| format!("unknown settings pane: {pane}"))?;
    permissions::open_url(url)
}

/// Reveals the `.app` in Finder so the user can drag it into a privacy list.
#[tauri::command]
pub fn reveal_app_bundle() -> Result<(), String> {
    permissions::reveal_app_bundle()
}

#[tauri::command]
pub async fn request_notification_permission() -> notifications::NotifyStatus {
    notifications::request().await
}

#[tauri::command]
pub fn send_test_notification(state: State<'_, AppState>) -> Result<(), String> {
    if !notifications::is_bundled() {
        return Err(
            "notifications need the packaged .app (not available in tauri dev)".to_string(),
        );
    }
    let lang = state.lang.lock().unwrap().clone();
    let (title, body) = if lang == "pt" {
        (
            "gdown-click",
            "Notificações funcionando — você será avisado quando um download terminar ou falhar.",
        )
    } else {
        (
            "gdown-click",
            "Notifications are working — you will be told when a download finishes or fails.",
        )
    };
    notifications::send(title, body);
    Ok(())
}

/// Result of really importing cookies through gdown's extractor (the code that runs on download).
#[derive(Debug, Serialize)]
pub struct BrowserCookieProbe {
    pub browser: String,
    pub ok: bool,
    /// Google cookies found (0 when the import failed).
    pub count: usize,
    pub detail: Option<String>,
}

/// Runs gdown's own cookie extractor so the test also covers the macOS keychain ("Brave Safe
/// Storage") and not just file access. Prints `OK <n>` or `ERR <message>` on the last line.
const COOKIE_PROBE_SCRIPT: &str = r#"
import sys
class L:
    def debug(self, m): pass
    def info(self, m): pass
    def warning(self, m): pass
    def error(self, m): print("ERR " + str(m))
try:
    from gdown._vendor._ytdlp_cookies import extract_cookies_from_browser
except Exception as exc:
    print("ERR extractor unavailable: " + str(exc))
    raise SystemExit(0)
try:
    found = 0
    for c in extract_cookies_from_browser(sys.argv[1], logger=L()):
        if c.domain == "google.com" or c.domain.endswith(".google.com"):
            found += 1
    print("OK " + str(found))
except Exception as exc:
    print("ERR " + repr(exc))
"#;

#[tauri::command]
pub async fn probe_browser_cookies(
    state: State<'_, AppState>,
    browser: String,
) -> Result<BrowserCookieProbe, String> {
    let browser = browser.trim().to_lowercase();
    const KNOWN: [&str; 7] = [
        "brave", "chrome", "chromium", "edge", "firefox", "safari", "vivaldi",
    ];
    if !KNOWN.contains(&browser.as_str()) {
        return Err(format!("unknown browser: {browser}"));
    }
    let gdown = state
        .mgr
        .gdown_command()
        .ok_or_else(|| "gdown não encontrado".to_string())?;
    let bin_dir = gdown
        .parent()
        .ok_or_else(|| "invalid gdown path".to_string())?
        .to_path_buf();
    let python = ["python3", "python"]
        .iter()
        .map(|name| bin_dir.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| "python do venv do gdown não encontrado".to_string())?;

    let browser_for_task = browser.clone();
    let run = tokio::task::spawn_blocking(move || {
        std::process::Command::new(&python)
            .args(["-c", COOKIE_PROBE_SCRIPT, &browser_for_task])
            .output()
    });

    let output = tokio::time::timeout(std::time::Duration::from_secs(45), run)
        .await
        .map_err(|_| "o teste demorou demais (o macOS pode estar pedindo acesso ao chaveiro)".to_string())?
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let last = stdout
        .lines()
        .rev()
        .find(|line| line.starts_with("OK ") || line.starts_with("ERR "))
        .unwrap_or("ERR sem resposta do extrator")
        .to_string();
    if let Some(count) = last.strip_prefix("OK ") {
        let count = count.trim().parse::<usize>().unwrap_or(0);
        return Ok(BrowserCookieProbe {
            browser,
            ok: count > 0,
            count,
            detail: if count == 0 {
                Some("nenhum cookie do Google na conta logada deste navegador".to_string())
            } else {
                None
            },
        });
    }
    Ok(BrowserCookieProbe {
        browser,
        ok: false,
        count: 0,
        detail: Some(last.trim_start_matches("ERR ").to_string()),
    })
}

/// Estado do bootstrap do gdown (primeiro uso / reinstalação).
#[tauri::command]
pub fn setup_status(app: AppHandle) -> bootstrap::SetupStatus {
    bootstrap::current(&app)
}

/// Reinstala o ambiente em background. `force` recria o venv — bloqueado com downloads ativos.
#[tauri::command]
pub fn run_setup(
    app: AppHandle,
    state: State<'_, AppState>,
    force: bool,
) -> Result<bootstrap::SetupStatus, String> {
    if force {
        let snap = state.mgr.snapshot();
        if snap.jobs.iter().any(|view| view.job.status.is_active()) {
            return Err("pare os downloads ativos antes de reinstalar o gdown".to_string());
        }
    }
    bootstrap::spawn(app.clone(), force);
    Ok(bootstrap::current(&app))
}
