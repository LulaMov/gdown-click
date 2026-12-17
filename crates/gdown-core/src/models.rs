use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

pub const APP_NAME: &str = "gdown-click";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_PORT: u16 = 8765;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("unrecognized Google Drive link: {0}")]
    InvalidUrl(String),
    #[error("invalid cookies browser: {0}")]
    InvalidBrowser(String),
    #[error("saved cookies not found; run `gdown-click cookies` or use browser extension")]
    MissingSharedCookies,
    #[error("job not found: {0}")]
    JobNotFound(String),
    #[error("pending request not found: {0}")]
    RequestNotFound(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DriveKind {
    Folder,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Queued,
    Running,
    Paused,
    Waiting,
    Done,
    Error,
    Canceled,
    Interrupted,
}

impl JobStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            JobStatus::Queued => "queued",
            JobStatus::Running => "running",
            JobStatus::Paused => "paused",
            JobStatus::Waiting => "waiting",
            JobStatus::Done => "done",
            JobStatus::Error => "error",
            JobStatus::Canceled => "canceled",
            JobStatus::Interrupted => "interrupted",
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self,
            JobStatus::Queued | JobStatus::Running | JobStatus::Paused | JobStatus::Waiting
        )
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            JobStatus::Done | JobStatus::Error | JobStatus::Canceled
        )
    }

    pub fn status_label(&self) -> &'static str {
        match self {
            JobStatus::Queued => "Na fila",
            JobStatus::Running => "Baixando",
            JobStatus::Paused => "Pausado",
            JobStatus::Waiting => "Reconectando",
            JobStatus::Done => "Concluído",
            JobStatus::Error => "Erro",
            JobStatus::Canceled => "Cancelado",
            JobStatus::Interrupted => "Interrompido",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobAction {
    Pause,
    Resume,
    Restart,
    Cancel,
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub destination: String,
    pub tries: u32,
    pub wait_secs: u64,
    pub timeout: u64,
    pub gdown_path: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<String>,
    pub focus_on_request: bool,
    pub auto_resume: bool,
    pub cookies_from_browser: String,
    /// Notify (system notification) when a download finishes or fails.
    pub notifications: bool,
    /// True once the first-run permission wizard was shown and dismissed.
    pub onboarded: bool,
}

impl Default for Config {
    fn default() -> Self {
        let home_downloads = dirs::download_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "~/Downloads".to_string());
        Self {
            destination: home_downloads,
            tries: 8,
            wait_secs: 10,
            timeout: 120,
            gdown_path: String::new(),
            port: DEFAULT_PORT,
            recent: Vec::new(),
            focus_on_request: true,
            auto_resume: true,
            cookies_from_browser: "brave".to_string(),
            notifications: true,
            onboarded: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfigPatch {
    pub destination: Option<String>,
    pub tries: Option<u32>,
    pub wait_secs: Option<u64>,
    pub timeout: Option<u64>,
    pub gdown_path: Option<String>,
    pub port: Option<u16>,
    pub focus_on_request: Option<bool>,
    pub auto_resume: Option<bool>,
    pub cookies_from_browser: Option<String>,
    pub notifications: Option<bool>,
    pub onboarded: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CookieInput {
    pub name: String,
    #[serde(default)]
    pub value: String,
    pub domain: String,
    #[serde(default = "default_cookie_path")]
    pub path: String,
    #[serde(default)]
    pub secure: bool,
    #[serde(default, rename = "httpOnly")]
    pub http_only: bool,
    #[serde(default)]
    pub session: bool,
    #[serde(default, rename = "expirationDate")]
    pub expiration_date: Option<f64>,
}

fn default_cookie_path() -> String {
    "/".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub private: bool,
    pub name: String,
    pub dest: String,
    pub mode: DriveKind,
    pub status: JobStatus,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub created_at: f64,
    #[serde(default)]
    pub started_at: Option<f64>,
    #[serde(default)]
    pub finished_at: Option<f64>,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default = "default_tries")]
    pub tries: u32,
    #[serde(default)]
    pub total_files: Option<u32>,
    #[serde(default)]
    pub done_files: u32,
    #[serde(default)]
    pub file_percent: Option<f64>,
    #[serde(default)]
    pub percent: f64,
    #[serde(default)]
    pub speed: Option<String>,
    #[serde(default)]
    pub eta: Option<String>,
    #[serde(default)]
    pub downloaded: Option<String>,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    #[serde(default)]
    pub remaining_bytes: Option<u64>,
    #[serde(default)]
    pub total_bytes_estimated: bool,
    #[serde(default)]
    pub current_file: Option<String>,
    #[serde(default)]
    pub resolved_path: Option<String>,
    #[serde(default)]
    pub log_path: String,
    #[serde(default)]
    pub cookie_file: Option<String>,
    #[serde(default)]
    pub cookies_from_browser: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub tracking: Option<String>,

    // Runtime-only flags (never serialized to jobs.json)
    #[serde(skip)]
    pub active_path: Option<String>,
    #[serde(skip)]
    pub cancel: bool,
    #[serde(skip)]
    pub restart: bool,
    #[serde(skip)]
    pub in_loop: bool,
    #[serde(skip)]
    pub adopted: bool,
    #[serde(skip)]
    pub error_now: Option<String>,
    #[serde(skip)]
    pub attempt_files: u32,
    #[serde(skip)]
    pub listing_error: Option<String>,
    #[serde(skip)]
    pub completed_bytes: u64,
    #[serde(skip)]
    pub file_downloaded_bytes: Option<u64>,
    #[serde(skip)]
    pub file_total_bytes: Option<u64>,
}

fn default_tries() -> u32 {
    8
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobView {
    #[serde(flatten)]
    pub job: Job,
    pub status_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewJobRequest {
    pub url: String,
    pub dest: Option<String>,
    pub title: Option<String>,
    pub cookies: Option<Vec<CookieInput>>,
    pub mode: Option<DriveKind>,
    #[serde(default)]
    pub use_shared_cookies: bool,
    pub cookies_from_browser: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingRequest {
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    pub kind: DriveKind,
    pub cookies: Vec<CookieInput>,
    pub created_at: f64,
    pub dest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingRequestPublic {
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    pub kind: DriveKind,
    pub created_at: f64,
    pub dest: String,
    pub cookie_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notice {
    pub id: String,
    pub text: String,
    pub error: bool,
    pub created_at: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedLogLine {
    pub seq: u64,
    pub ts: f64,
    pub job_id: String,
    pub job_name: String,
    pub text: String,
    #[serde(default)]
    pub is_progress: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GdownInfo {
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub app: String,
    pub version: String,
    pub notices: Vec<Notice>,
    pub config: Config,
    pub gdown: GdownInfo,
    pub jobs: Vec<JobView>,
    pub pending: Vec<PendingRequestPublic>,
    pub counts: HashMap<String, usize>,
    pub log_seq: u64,
    pub last_log: Option<UnifiedLogLine>,
}