use crate::config::{
    expand_tilde, expand_tilde_path, load_config, load_jobs, save_config, save_jobs, AppPaths,
};
use crate::cookies::write_cookie_file;
use crate::models::{
    Config, ConfigPatch, CookieInput, CoreError, DriveKind, GdownInfo, Job, JobAction, JobStatus,
    JobView, NewJobRequest, Notice, PendingRequest, PendingRequestPublic, Snapshot,
    UnifiedLogLine, APP_NAME, APP_VERSION,
};
use crate::parser::{finalize_job_bytes, first_line, handle_line, is_tqdm_progress_line};
use crate::process::{
    find_orphan_pid, pause_group, pid_alive, pid_is_job, resume_group, spawn_gdown_detached,
    ActiveProcess,
};
use crate::url::{drive_kind, fetch_title, normalize_drive_url};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, Notify};
use uuid::Uuid;

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn short_id(len: usize) -> String {
    let raw = Uuid::new_v4().simple().to_string();
    raw.chars().take(len).collect()
}

const MAX_UNIFIED_LOG: usize = 800;

struct ManagerState {
    config: Config,
    jobs: Vec<Job>,
    pending: Vec<PendingRequest>,
    notices: Vec<Notice>,
    procs: HashMap<String, Arc<StdMutex<ActiveProcess>>>,
    stop_flag: bool,
    browser_ok: Option<bool>,
    unified_log: VecDeque<UnifiedLogLine>,
    log_seq: u64,
}

impl ManagerState {
    fn push_log(&mut self, job_id: &str, job_name: &str, text: &str, ts: f64) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        let is_prog = is_tqdm_progress_line(trimmed);
        self.log_seq = self.log_seq.wrapping_add(1);
        let seq = self.log_seq;

        if is_prog {
            if let Some(back) = self.unified_log.back_mut() {
                if back.job_id == job_id && back.is_progress {
                    back.seq = seq;
                    back.ts = ts;
                    back.text = trimmed.to_string();
                    return;
                }
            }
        }

        self.unified_log.push_back(UnifiedLogLine {
            seq,
            ts,
            job_id: job_id.to_string(),
            job_name: job_name.to_string(),
            text: trimmed.to_string(),
            is_progress: is_prog,
        });
        while self.unified_log.len() > MAX_UNIFIED_LOG {
            self.unified_log.pop_front();
        }
    }
}

pub struct JobManager {
    paths: AppPaths,
    gdown_override: Option<PathBuf>,
    state: StdMutex<ManagerState>,
    wake: Notify,
    events_tx: broadcast::Sender<Snapshot>,
    /// `gdown --version` spawns a Python process; snapshots are emitted on every
    /// progress line, so the version is looked up once per gdown binary.
    gdown_ver_cache: StdMutex<Option<(PathBuf, Option<String>)>>,
}

impl JobManager {
    pub fn new(paths: AppPaths, gdown_override: Option<PathBuf>) -> Arc<Self> {
        let _ = paths.ensure_dirs();
        let config = load_config(&paths);
        let mut jobs = load_jobs(&paths);
        let mut to_adopt: Vec<(String, String, Arc<StdMutex<ActiveProcess>>)> = Vec::new();
        let mut procs: HashMap<String, Arc<StdMutex<ActiveProcess>>> = HashMap::new();

        for job in &mut jobs {
            job.adopted = false;
            job.tracking = None;
            if job.status.is_active() {
                let mut valid_pid = job
                    .pid
                    .filter(|&p| pid_is_job(p, &job.url));
                if valid_pid.is_none() {
                    if let Some(found) = find_orphan_pid(&job.url) {
                        valid_pid = Some(found);
                        job.pid = Some(found);
                    }
                }
                if let Some(pid) = valid_pid {
                    job.status = JobStatus::Running;
                    job.phase = "acompanhando processo que ficou rodando".to_string();
                    job.adopted = true;
                    job.tracking = Some("log".to_string());
                    job.done_files = 0;
                    job.active_path = None;
                    job.paused = false;
                    let proc_arc = Arc::new(StdMutex::new(ActiveProcess::Orphan(pid)));
                    procs.insert(job.id.clone(), proc_arc.clone());
                    to_adopt.push((job.id.clone(), job.log_path.clone(), proc_arc));
                } else {
                    job.pid = None;
                    if job.paused {
                        job.status = JobStatus::Paused;
                        job.phase = "pausado (app reaberto)".to_string();
                    } else if matches!(job.status, JobStatus::Running | JobStatus::Waiting)
                        && config.auto_resume
                    {
                        job.status = JobStatus::Queued;
                        job.phase = "retomando automaticamente".to_string();
                        job.attempts = 0;
                    } else if job.status != JobStatus::Queued {
                        job.status = JobStatus::Interrupted;
                        job.phase = "app foi fechado durante o download".to_string();
                    }
                }
            }
        }

        let mut init_state = ManagerState {
            config,
            jobs,
            pending: Vec::new(),
            notices: Vec::new(),
            procs,
            stop_flag: false,
            browser_ok: None,
            unified_log: VecDeque::new(),
            log_seq: 0,
        };

        // Backfill unified log from recent non-adopted jobs on disk
        let adopted_ids: std::collections::HashSet<&str> =
            to_adopt.iter().map(|(id, _, _)| id.as_str()).collect();
        let mut hist_jobs: Vec<(String, String, String, f64)> = init_state
            .jobs
            .iter()
            .filter(|j| !adopted_ids.contains(j.id.as_str()) && !j.log_path.is_empty())
            .map(|j| {
                let ts = j.finished_at.or(j.started_at).unwrap_or(j.created_at);
                (j.id.clone(), j.name.clone(), j.log_path.clone(), ts)
            })
            .collect();
        hist_jobs.sort_by(|a, b| a.3.partial_cmp(&b.3).unwrap_or(std::cmp::Ordering::Equal));
        let start_idx = hist_jobs.len().saturating_sub(8);
        for (jid, jname, lpath, ts) in &hist_jobs[start_idx..] {
            if let Ok(tail) = read_file_tail(Path::new(lpath), 4000) {
                for line in tail.lines() {
                    init_state.push_log(jid, jname, line, *ts);
                }
            }
        }

        let (events_tx, _) = broadcast::channel(64);
        let mgr = Arc::new(Self {
            paths,
            gdown_override,
            state: StdMutex::new(init_state),
            wake: Notify::new(),
            gdown_ver_cache: StdMutex::new(None),
            events_tx,
        });

        for (job_id, log_path, proc_arc) in to_adopt {
            let mgr_clone = Arc::clone(&mgr);
            tokio::spawn(async move {
                mgr_clone.watch_orphan(job_id, log_path, proc_arc).await;
            });
        }

        let worker_mgr = Arc::clone(&mgr);
        tokio::spawn(async move {
            worker_mgr.worker_loop().await;
        });

        mgr
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    fn pyshim_dir(&self) -> Option<PathBuf> {
        crate::pyshim::ensure_pyshim(&self.paths.config_dir).ok()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Snapshot> {
        self.events_tx.subscribe()
    }

    fn emit_snapshot(&self) {
        if self.events_tx.receiver_count() > 0 {
            let _ = self.events_tx.send(self.snapshot());
        }
    }

    fn save_jobs_locked(&self, state: &ManagerState) {
        let _ = save_jobs(&self.paths, &state.jobs);
    }

    pub fn gdown_command(&self) -> Option<PathBuf> {
        if let Some(ref ov) = self.gdown_override {
            if ov.is_file() {
                return Some(ov.clone());
            }
        }
        if let Ok(env_path) = std::env::var("GDOWN_CLICK_GDOWN") {
            let p = PathBuf::from(env_path.trim());
            if p.is_file() {
                return Some(p);
            }
        }
        let custom = {
            let st = self.state.lock().unwrap();
            st.config.gdown_path.trim().to_string()
        };
        if !custom.is_empty() {
            let p = expand_tilde_path(&custom);
            if p.is_file() {
                return Some(p);
            }
        }
        let mut candidates = Vec::new();
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local/share/gdown-click/venv/bin/gdown"));
        }
        candidates.push(PathBuf::from("/opt/homebrew/bin/gdown"));
        candidates.push(PathBuf::from("/usr/local/bin/gdown"));
        for cand in candidates {
            if cand.is_file() {
                return Some(cand);
            }
        }
        find_in_path("gdown")
    }

    pub fn gdown_version(&self) -> Option<String> {
        let cmd = self.gdown_command()?;
        let out = Command::new(cmd).arg("--version").output().ok()?;
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        let re = regex::Regex::new(r"(\d+\.\d+\.\d+)").ok()?;
        re.captures(&text)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .or_else(|| Some("?".to_string()))
    }

    fn cached_gdown_version(&self, path: &Path) -> Option<String> {
        if let Some((cached_path, ver)) = self.gdown_ver_cache.lock().unwrap().as_ref() {
            if cached_path == path {
                return ver.clone();
            }
        }
        let ver = self.gdown_version();
        *self.gdown_ver_cache.lock().unwrap() = Some((path.to_path_buf(), ver.clone()));
        ver
    }

    pub fn snapshot(&self) -> Snapshot {
        let gdown_cmd = self.gdown_command();
        let gdown_ver = gdown_cmd
            .as_deref()
            .and_then(|p| self.cached_gdown_version(p));

        let st = self.state.lock().unwrap();
        let mut jobs: Vec<Job> = st.jobs.clone();
        jobs.sort_by(|a, b| {
            b.created_at
                .partial_cmp(&a.created_at)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let job_views: Vec<JobView> = jobs
            .into_iter()
            .map(|mut j| {
                if j.tries == 0 {
                    j.tries = st.config.tries.max(1);
                }
                let label = j.status.status_label().to_string();
                JobView {
                    job: j,
                    status_label: label,
                }
            })
            .collect();

        let pending: Vec<PendingRequestPublic> = st
            .pending
            .iter()
            .map(|p| PendingRequestPublic {
                id: p.id.clone(),
                url: p.url.clone(),
                title: p.title.clone(),
                kind: p.kind,
                created_at: p.created_at,
                dest: p.dest.clone(),
                cookie_count: p.cookies.len(),
            })
            .collect();

        let mut counts: HashMap<String, usize> = HashMap::new();
        for j in &st.jobs {
            *counts.entry(j.status.as_str().to_string()).or_insert(0) += 1;
        }

        Snapshot {
            app: APP_NAME.to_string(),
            version: APP_VERSION.to_string(),
            notices: st.notices.clone(),
            config: st.config.clone(),
            gdown: GdownInfo {
                path: gdown_cmd.map(|p| p.to_string_lossy().into_owned()),
                version: gdown_ver,
            },
            jobs: job_views,
            pending,
            counts,
            log_seq: st.log_seq,
            last_log: st.unified_log.back().cloned(),
        }
    }

    pub fn unified_log(&self) -> Vec<UnifiedLogLine> {
        let st = self.state.lock().unwrap();
        st.unified_log.iter().cloned().collect()
    }

    pub fn clear_unified_log(&self) {
        {
            let mut st = self.state.lock().unwrap();
            st.unified_log.clear();
            st.log_seq = st.log_seq.wrapping_add(1);
        }
        self.emit_snapshot();
    }

    pub fn new_job(&self, req: NewJobRequest) -> Result<(Job, bool), CoreError> {
        let url = normalize_drive_url(&req.url);
        let kind = req
            .mode
            .or_else(|| drive_kind(&url))
            .ok_or_else(|| CoreError::InvalidUrl(url.clone()))?;

        let (dest, tries) = {
            let st = self.state.lock().unwrap();
            let d = req
                .dest
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&st.config.destination);
            (expand_tilde(d), st.config.tries.max(1))
        };

        {
            let st = self.state.lock().unwrap();
            if let Some(existing) = st
                .jobs
                .iter()
                .find(|j| j.url == url && j.dest == dest && j.status.is_active())
            {
                return Ok((existing.clone(), true));
            }
        }

        let job_id = short_id(10);
        fs::create_dir_all(&dest)?;
        self.paths.ensure_dirs()?;

        let mut browser = req
            .cookies_from_browser
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if !matches!(
            browser.as_str(),
            "" | "safari" | "chrome" | "firefox" | "brave"
        ) {
            return Err(CoreError::InvalidBrowser(browser));
        }

        let mut cookie_file: Option<String> = None;
        if let Some(ref cookies) = req.cookies {
            if !cookies.is_empty() {
                if let Ok(path) = write_cookie_file(&self.paths.cookie_dir, &job_id, cookies) {
                    cookie_file = Some(path.to_string_lossy().into_owned());
                }
                browser.clear();
            }
        }
        if cookie_file.is_none() && browser.is_empty() && req.use_shared_cookies {
            let shared = self.paths.cookie_dir.join("_shared.txt");
            if !shared.is_file() {
                return Err(CoreError::MissingSharedCookies);
            }
            cookie_file = Some(shared.to_string_lossy().into_owned());
        }

        let default_name = match kind {
            DriveKind::Folder => "Pasta do Drive",
            DriveKind::File => "Arquivo do Drive",
        };
        let name = req
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_name)
            .to_string();

        let job = Job {
            id: job_id.clone(),
            url,
            private: cookie_file.is_some() || !browser.is_empty(),
            name,
            dest: dest.clone(),
            mode: kind,
            status: JobStatus::Queued,
            phase: "na fila".to_string(),
            created_at: now_secs(),
            started_at: None,
            finished_at: None,
            attempts: 0,
            tries,
            total_files: None,
            done_files: 0,
            file_percent: None,
            percent: 0.0,
            speed: None,
            eta: None,
            downloaded: None,
            downloaded_bytes: 0,
            total_bytes: None,
            remaining_bytes: None,
            total_bytes_estimated: false,
            current_file: None,
            resolved_path: None,
            log_path: self
                .paths
                .log_dir
                .join(format!("{job_id}.log"))
                .to_string_lossy()
                .into_owned(),
            cookie_file,
            cookies_from_browser: if browser.is_empty() {
                None
            } else {
                Some(browser)
            },
            error: None,
            pid: None,
            paused: false,
            tracking: None,
            active_path: None,
            cancel: false,
            restart: false,
            in_loop: false,
            adopted: false,
            error_now: None,
            attempt_files: 0,
            listing_error: None,
            completed_bytes: 0,
            file_downloaded_bytes: None,
            file_total_bytes: None,
        };

        {
            let mut st = self.state.lock().unwrap();
            st.push_log(
                &job.id,
                &job.name,
                &format!("Queued: {} -> {}", job.url, job.dest),
                job.created_at,
            );
            st.jobs.push(job.clone());
            self.save_jobs_locked(&st);
        }
        self.wake.notify_waiters();
        self.emit_snapshot();
        Ok((job, false))
    }

    pub fn update_config(&self, patch: ConfigPatch) -> Config {
        let cfg = {
            let mut st = self.state.lock().unwrap();
            if let Some(d) = patch.destination {
                let expanded = expand_tilde(&d);
                if !expanded.is_empty() {
                    st.config.destination = expanded;
                }
            }
            st.config.recent.clear();
            if let Some(t) = patch.tries {
                st.config.tries = t.max(1);
            }
            if let Some(w) = patch.wait_secs {
                st.config.wait_secs = w.max(1);
            }
            if let Some(to) = patch.timeout {
                st.config.timeout = to.max(5);
            }
            if let Some(gp) = patch.gdown_path {
                st.config.gdown_path = gp;
            }
            if let Some(port) = patch.port {
                if port > 0 {
                    st.config.port = port;
                }
            }
            if let Some(f) = patch.focus_on_request {
                st.config.focus_on_request = f;
            }
            if let Some(a) = patch.auto_resume {
                st.config.auto_resume = a;
            }
            if let Some(cb) = patch.cookies_from_browser {
                st.config.cookies_from_browser = cb;
            }
            if let Some(n) = patch.notifications {
                st.config.notifications = n;
            }
            if let Some(o) = patch.onboarded {
                st.config.onboarded = o;
            }
            let _ = save_config(&self.paths, &st.config);
            st.config.clone()
        };
        self.emit_snapshot();
        cfg
    }

    pub fn add_pending(
        &self,
        url: &str,
        title: Option<String>,
        cookies: Vec<CookieInput>,
        dest: Option<String>,
    ) -> Result<PendingRequest, CoreError> {
        let normalized = normalize_drive_url(url);
        let kind =
            drive_kind(&normalized).ok_or_else(|| CoreError::InvalidUrl(normalized.clone()))?;
        let req = {
            let mut st = self.state.lock().unwrap();
            let target_dest = expand_tilde(
                dest.as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&st.config.destination),
            );
            let req = PendingRequest {
                id: short_id(8),
                url: normalized.clone(),
                title: title.filter(|t| !t.trim().is_empty()),
                kind,
                cookies,
                created_at: now_secs(),
                dest: target_dest,
            };
            st.pending.retain(|p| p.url != normalized);
            st.pending.push(req.clone());
            req
        };
        self.emit_snapshot();
        Ok(req)
    }

    pub fn answer_pending(
        &self,
        req_id: &str,
        accept: bool,
        dest: Option<String>,
    ) -> Result<Option<(Job, bool)>, CoreError> {
        let req = {
            let mut st = self.state.lock().unwrap();
            let pos = st
                .pending
                .iter()
                .position(|p| p.id == req_id)
                .ok_or_else(|| CoreError::RequestNotFound(req_id.to_string()))?;
            st.pending.remove(pos)
        };
        if !accept {
            self.emit_snapshot();
            return Ok(None);
        }
        let job_res = self.new_job(NewJobRequest {
            url: req.url,
            dest: Some(dest.unwrap_or(req.dest)),
            title: req.title,
            cookies: Some(req.cookies),
            mode: Some(req.kind),
            use_shared_cookies: false,
            cookies_from_browser: None,
        })?;
        Ok(Some(job_res))
    }

    pub fn add_notice(&self, text: &str, error: bool) -> Option<Notice> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let notice = Notice {
            id: short_id(8),
            text: trimmed.to_string(),
            error,
            created_at: now_secs(),
        };
        {
            let mut st = self.state.lock().unwrap();
            st.notices.insert(0, notice.clone());
            st.notices.truncate(5);
        }
        self.emit_snapshot();
        Some(notice)
    }

    pub fn read_log_tail(&self, job_id: &str, max_bytes: usize) -> Result<String, CoreError> {
        let log_path = {
            let st = self.state.lock().unwrap();
            st.jobs
                .iter()
                .find(|j| j.id == job_id)
                .map(|j| j.log_path.clone())
                .ok_or_else(|| CoreError::JobNotFound(job_id.to_string()))?
        };
        let text = match read_file_tail(Path::new(&log_path), max_bytes) {
            Ok(t) => t,
            Err(_) => "(sem log)".to_string(),
        };
        Ok(text.replace('\r', "\n"))
    }

    pub async fn clear_finished(self: &Arc<Self>) -> usize {
        let ids: Vec<String> = {
            let st = self.state.lock().unwrap();
            st.jobs
                .iter()
                .filter(|j| j.status.is_terminal())
                .map(|j| j.id.clone())
                .collect()
        };
        let mut count = 0;
        for id in ids {
            if self.action(&id, JobAction::Remove).await.is_ok() {
                count += 1;
            }
        }
        count
    }

    pub async fn action(self: &Arc<Self>, job_id: &str, act: JobAction) -> Result<Option<Job>, CoreError> {
        match act {
            JobAction::Pause => {
                let proc_arc = {
                    let st = self.state.lock().unwrap();
                    if !st.jobs.iter().any(|j| j.id == job_id) {
                        return Err(CoreError::JobNotFound(job_id.to_string()));
                    }
                    st.procs.get(job_id).cloned()
                };
                if let Some(arc) = proc_arc {
                    let pid = arc.lock().unwrap().pid();
                    pause_group(pid);
                }
                let updated = {
                    let mut st = self.state.lock().unwrap();
                    let job = st
                        .jobs
                        .iter_mut()
                        .find(|j| j.id == job_id)
                        .ok_or_else(|| CoreError::JobNotFound(job_id.to_string()))?;
                    if matches!(
                        job.status,
                        JobStatus::Running | JobStatus::Waiting | JobStatus::Queued
                    ) {
                        job.paused = true;
                        job.status = JobStatus::Paused;
                        job.phase = "pausado".to_string();
                    }
                    let res = job.clone();
                    st.push_log(&res.id, &res.name, "Paused", now_secs());
                    self.save_jobs_locked(&st);
                    res
                };
                self.emit_snapshot();
                Ok(Some(updated))
            }

            JobAction::Resume => {
                let mut adopt_args: Option<(String, String, Arc<StdMutex<ActiveProcess>>)> = None;
                let mut should_wake = false;
                let updated = {
                    let mut st = self.state.lock().unwrap();
                    let proc_arc = st.procs.get(job_id).cloned();
                    let job = st
                        .jobs
                        .iter_mut()
                        .find(|j| j.id == job_id)
                        .ok_or_else(|| CoreError::JobNotFound(job_id.to_string()))?;
                    if job.status == JobStatus::Paused && proc_arc.is_some() {
                        let pid = proc_arc.as_ref().unwrap().lock().unwrap().pid();
                        resume_group(pid);
                        job.paused = false;
                        job.status = JobStatus::Running;
                        job.phase = "retomando".to_string();
                    } else if matches!(
                        job.status,
                        JobStatus::Interrupted | JobStatus::Error | JobStatus::Canceled
                    ) && job.pid.map(|p| pid_is_job(p, &job.url)).unwrap_or(false)
                    {
                        let pid = job.pid.unwrap();
                        job.paused = false;
                        job.error = None;
                        job.cancel = false;
                        job.restart = false;
                        job.status = JobStatus::Running;
                        job.phase = "acompanhando processo que ficou rodando".to_string();
                        job.adopted = true;
                        job.tracking = Some("log".to_string());
                        job.done_files = 0;
                        job.active_path = None;
                        let arc = Arc::new(StdMutex::new(ActiveProcess::Orphan(pid)));
                        adopt_args = Some((job.id.clone(), job.log_path.clone(), arc));
                    } else if job.in_loop {
                        job.paused = false;
                        job.status = JobStatus::Running;
                        job.phase = "retomando".to_string();
                    } else if matches!(
                        job.status,
                        JobStatus::Paused
                            | JobStatus::Interrupted
                            | JobStatus::Error
                            | JobStatus::Canceled
                    ) {
                        job.paused = false;
                        job.status = JobStatus::Queued;
                        job.phase = "na fila".to_string();
                        job.attempts = 0;
                        job.error = None;
                        job.cancel = false;
                        job.restart = false;
                        should_wake = true;
                    }
                    let res = job.clone();
                    if let Some((_, _, ref arc)) = adopt_args {
                        st.procs.insert(job_id.to_string(), arc.clone());
                    }
                    st.push_log(&res.id, &res.name, "Resumed", now_secs());
                    self.save_jobs_locked(&st);
                    res
                };
                if let Some((jid, lp, arc)) = adopt_args {
                    let mgr_clone = Arc::clone(self);
                    tokio::spawn(async move {
                        mgr_clone.watch_orphan(jid, lp, arc).await;
                    });
                }
                if should_wake {
                    self.wake.notify_waiters();
                }
                self.emit_snapshot();
                Ok(Some(updated))
            }

            JobAction::Restart => {
                let (proc_arc, updated) = {
                    let mut st = self.state.lock().unwrap();
                    let proc_arc = st.procs.get(job_id).cloned();
                    let job = st
                        .jobs
                        .iter_mut()
                        .find(|j| j.id == job_id)
                        .ok_or_else(|| CoreError::JobNotFound(job_id.to_string()))?;
                    job.paused = false;
                    job.attempts = 0;
                    job.done_files = 0;
                    job.percent = 0.0;
                    job.file_percent = None;
                    job.downloaded = None;
                    job.downloaded_bytes = 0;
                    job.total_bytes = None;
                    job.remaining_bytes = None;
                    job.total_bytes_estimated = false;
                    job.completed_bytes = 0;
                    job.file_downloaded_bytes = None;
                    job.file_total_bytes = None;
                    job.speed = None;
                    job.eta = None;
                    job.error = None;
                    job.cancel = false;
                    if proc_arc.is_some() {
                        job.restart = true;
                        job.status = JobStatus::Running;
                        job.phase = "reiniciando".to_string();
                    } else {
                        job.restart = false;
                        job.status = JobStatus::Queued;
                        job.phase = "na fila".to_string();
                    }
                    let res = job.clone();
                    st.push_log(&res.id, &res.name, "Restarting", now_secs());
                    self.save_jobs_locked(&st);
                    (proc_arc, res)
                };
                if let Some(arc) = proc_arc {
                    let _ = tokio::task::spawn_blocking(move || {
                        arc.lock()
                            .unwrap()
                            .terminate_gracefully(Duration::from_secs(5));
                    })
                    .await;
                } else {
                    self.wake.notify_waiters();
                }
                self.emit_snapshot();
                Ok(Some(updated))
            }

            JobAction::Cancel => {
                let (proc_arc, updated) = {
                    let mut st = self.state.lock().unwrap();
                    let proc_arc = st.procs.get(job_id).cloned();
                    let job = st
                        .jobs
                        .iter_mut()
                        .find(|j| j.id == job_id)
                        .ok_or_else(|| CoreError::JobNotFound(job_id.to_string()))?;
                    job.cancel = true;
                    job.paused = false;
                    if proc_arc.is_none() {
                        job.status = JobStatus::Canceled;
                        job.phase = "cancelado".to_string();
                        job.finished_at = Some(now_secs());
                    }
                    let res = job.clone();
                    st.push_log(&res.id, &res.name, "Canceled", now_secs());
                    self.save_jobs_locked(&st);
                    (proc_arc, res)
                };
                if let Some(arc) = proc_arc {
                    let _ = tokio::task::spawn_blocking(move || {
                        arc.lock()
                            .unwrap()
                            .terminate_gracefully(Duration::from_secs(5));
                    })
                    .await;
                }
                self.wake.notify_waiters();
                self.emit_snapshot();
                Ok(Some(updated))
            }

            JobAction::Remove => {
                let proc_arc = {
                    let mut st = self.state.lock().unwrap();
                    let proc_arc = st.procs.get(job_id).cloned();
                    let job = st
                        .jobs
                        .iter_mut()
                        .find(|j| j.id == job_id)
                        .ok_or_else(|| CoreError::JobNotFound(job_id.to_string()))?;
                    job.cancel = true;
                    job.paused = false;
                    proc_arc
                };
                self.wake.notify_waiters();
                if let Some(arc) = proc_arc {
                    let _ = tokio::task::spawn_blocking(move || {
                        arc.lock()
                            .unwrap()
                            .terminate_gracefully(Duration::from_secs(5));
                    })
                    .await;
                    tokio::time::sleep(Duration::from_millis(150)).await;
                }
                let cookie_to_delete = {
                    let mut st = self.state.lock().unwrap();
                    let mut cf: Option<String> = None;
                    if let Some(pos) = st.jobs.iter().position(|j| j.id == job_id) {
                        let removed = st.jobs.remove(pos);
                        cf = removed.cookie_file;
                    }
                    st.procs.remove(job_id);
                    self.save_jobs_locked(&st);
                    cf
                };
                if let Some(cf) = cookie_to_delete {
                    let p = Path::new(&cf);
                    if p.file_name().and_then(|n| n.to_str()) != Some("_shared.txt") && p.is_file()
                    {
                        let _ = fs::remove_file(p);
                    }
                }
                self.emit_snapshot();
                Ok(None)
            }
        }
    }

    pub fn shutdown(&self) {
        let mut st = self.state.lock().unwrap();
        st.stop_flag = true;
        let live_pids: Vec<(String, Option<u32>)> = st
            .procs
            .iter()
            .map(|(jid, arc)| {
                let pid = arc.lock().unwrap().pid();
                (jid.clone(), if pid_alive(pid) { Some(pid) } else { None })
            })
            .collect();
        for (jid, pid_opt) in live_pids {
            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == jid) {
                job.pid = pid_opt;
            }
        }
        self.save_jobs_locked(&st);
        self.wake.notify_waiters();
    }

    fn is_stopped(&self) -> bool {
        self.state.lock().unwrap().stop_flag
    }

    async fn worker_loop(self: Arc<Self>) {
        loop {
            if self.is_stopped() {
                return;
            }
            let next_job_id: Option<String> = {
                let st = self.state.lock().unwrap();
                let busy = st.jobs.iter().any(|j| {
                    matches!(
                        j.status,
                        JobStatus::Running | JobStatus::Paused | JobStatus::Waiting
                    )
                });
                if busy {
                    None
                } else {
                    st.jobs
                        .iter()
                        .find(|j| j.status == JobStatus::Queued)
                        .map(|j| j.id.clone())
                }
            };
            let Some(job_id) = next_job_id else {
                tokio::select! {
                    _ = self.wake.notified() => {}
                    _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                }
                continue;
            };
            self.run_job(&job_id).await;
        }
    }

    async fn run_job(&self, job_id: &str) {
        {
            let mut st = self.state.lock().unwrap();
            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                job.in_loop = true;
            } else {
                return;
            }
        }
        self.run_job_inner(job_id).await;
        {
            let mut st = self.state.lock().unwrap();
            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                job.in_loop = false;
            }
        }
    }

    async fn run_job_inner(&self, job_id: &str) {
        let Some(gdown) = self.gdown_command() else {
            let mut st = self.state.lock().unwrap();
            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                job.status = JobStatus::Error;
                job.error = Some("gdown não encontrado. Instale com: pip install gdown".to_string());
                self.save_jobs_locked(&st);
            }
            self.emit_snapshot();
            return;
        };

        let (dest, log_path) = {
            let mut st = self.state.lock().unwrap();
            let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) else {
                return;
            };
            job.started_at = job.started_at.or_else(|| Some(now_secs()));
            job.finished_at = None;
            job.attempts = 0;
            job.cancel = false;
            job.restart = false;
            job.paused = false;
            job.error = None;
            job.status = JobStatus::Running;
            job.phase = "conectando ao Drive".to_string();
            job.file_percent = None;
            job.speed = None;
            job.eta = None;
            job.done_files = 0;
            job.active_path = None;
            job.percent = 0.0;
            let dest = job.dest.clone();
            let lp = job.log_path.clone();
            self.save_jobs_locked(&st);
            (dest, lp)
        };
        let _ = fs::create_dir_all(&dest);
        let _ = self.paths.ensure_dirs();
        self.emit_snapshot();

        self.preflight(job_id, &gdown).await;

        let (tries, wait_secs, timeout) = {
            let st = self.state.lock().unwrap();
            (
                st.config.tries.max(1),
                st.config.wait_secs.max(1),
                st.config.timeout.max(5),
            )
        };

        loop {
            if self.is_stopped() {
                return;
            }

            let (canceled, url, mode, name, ck_file, job_browser, attempt, should_pause) = {
                let mut st = self.state.lock().unwrap();
                let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) else {
                    return;
                };
                if job.cancel {
                    job.status = JobStatus::Canceled;
                    job.phase = "cancelado".to_string();
                    job.finished_at = Some(now_secs());
                    self.save_jobs_locked(&st);
                    drop(st);
                    self.emit_snapshot();
                    return;
                }
                job.attempts += 1;
                let attempt = job.attempts;
                job.status = JobStatus::Running;
                job.phase = if attempt == 1 {
                    "iniciando gdown".to_string()
                } else {
                    format!("tentativa {attempt}")
                };
                job.file_percent = None;
                job.speed = None;
                job.eta = None;
                job.error_now = None;
                job.attempt_files = 0;
                job.done_files = 0;
                job.active_path = None;
                job.completed_bytes = 0;
                job.file_downloaded_bytes = None;
                job.file_total_bytes = None;
                let ck = job
                    .cookie_file
                    .as_ref()
                    .filter(|p| Path::new(p).is_file())
                    .cloned();
                (
                    false,
                    normalize_drive_url(&job.url),
                    job.mode,
                    job.name.clone(),
                    ck,
                    job.cookies_from_browser.clone().unwrap_or_default(),
                    attempt,
                    job.paused,
                )
            };
            let _ = canceled;
            self.emit_snapshot();

            let mut out_flag = if dest.ends_with(std::path::MAIN_SEPARATOR) {
                dest.clone()
            } else {
                format!("{dest}{}", std::path::MAIN_SEPARATOR)
            };
            if mode == DriveKind::Folder {
                let trimmed_dest = dest.trim_end_matches(std::path::MAIN_SEPARATOR);
                let base = Path::new(trimmed_dest)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                if !name.trim().is_empty() && !base.is_empty() && base == name.trim() {
                    out_flag = trimmed_dest.to_string();
                }
            }

            let mut args = vec![
                url,
                "--continue".to_string(),
                "--retries".to_string(),
                "3".to_string(),
                "--timeout".to_string(),
                timeout.to_string(),
                "-O".to_string(),
                out_flag,
            ];
            if mode == DriveKind::Folder {
                args.push("--folder".to_string());
            }
            if let Some(ref ck) = ck_file {
                args.push("--cookies".to_string());
                args.push(ck.clone());
            } else if !job_browser.trim().is_empty() {
                args.push("--cookies-from-browser".to_string());
                args.push(job_browser.trim().to_string());
            } else {
                args.push("--no-cookies".to_string());
            }

            // Write attempt header and record offset before spawning gdown
            let start_pos = match OpenOptions::new().create(true).append(true).open(&log_path) {
                Ok(mut fh) => {
                    let header = format!(
                        "\n=== gdown-click | tentativa {attempt} ===\n{} {}\n\n",
                        gdown.display(),
                        args.join(" ")
                    );
                    let _ = fh.write_all(header.as_bytes());
                    let _ = fh.flush();
                    fh.seek(SeekFrom::End(0)).unwrap_or(0)
                }
                Err(exc) => {
                    let mut st = self.state.lock().unwrap();
                    if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                        job.status = JobStatus::Error;
                        job.error = Some(format!("não consegui abrir o log: {exc}"));
                        self.save_jobs_locked(&st);
                    }
                    self.emit_snapshot();
                    return;
                }
            };

            let shim_dir = self.pyshim_dir();
            let child = match spawn_gdown_detached(
                &gdown,
                &args,
                Path::new(&dest),
                Path::new(&log_path),
                shim_dir.as_deref(),
            ) {
                Ok(c) => c,
                Err(exc) => {
                    let mut st = self.state.lock().unwrap();
                    if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                        job.status = JobStatus::Error;
                        job.error = Some(format!("não foi possível iniciar o gdown: {exc}"));
                        self.save_jobs_locked(&st);
                    }
                    self.emit_snapshot();
                    return;
                }
            };

            let pid = child.id();
            let proc_arc = Arc::new(StdMutex::new(ActiveProcess::Owned(child)));
            if should_pause {
                pause_group(pid);
            }
            {
                let mut st = self.state.lock().unwrap();
                if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.pid = Some(pid);
                    job.status = if job.paused {
                        JobStatus::Paused
                    } else {
                        JobStatus::Running
                    };
                }
                st.procs.insert(job_id.to_string(), proc_arc.clone());
                self.save_jobs_locked(&st);
            }
            self.emit_snapshot();

            let rc_opt = self.pump_log(job_id, &log_path, &proc_arc, start_pos).await;

            // If shutdown occurred while gdown was running, exit cleanly without killing or mutating status
            if rc_opt.is_none() || self.is_stopped() {
                return;
            }
            let rc = rc_opt.unwrap_or(-1);

            {
                let mut st = self.state.lock().unwrap();
                st.procs.remove(job_id);
                if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.pid = None;
                }
            }

            let (is_cancel, is_restart, processed, expected, has_ck, error_now) = {
                let mut st = self.state.lock().unwrap();
                let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) else {
                    return;
                };
                if job.cancel {
                    job.status = JobStatus::Canceled;
                    job.phase = "cancelado".to_string();
                    job.finished_at = Some(now_secs());
                    self.save_jobs_locked(&st);
                    drop(st);
                    self.emit_snapshot();
                    return;
                }
                if job.restart {
                    job.restart = false;
                    job.attempts = 0;
                    (false, true, 0, None, false, None)
                } else {
                    (
                        false,
                        false,
                        job.attempt_files,
                        job.total_files,
                        job.cookie_file
                            .as_ref()
                            .map(|p| Path::new(p).is_file())
                            .unwrap_or(false),
                        job.error_now.clone(),
                    )
                }
            };
            let _ = is_cancel;
            if is_restart {
                continue;
            }

            if rc == 0 {
                if mode == DriveKind::Folder && processed == 0 {
                    let (browser, browser_ok) = {
                        let st = self.state.lock().unwrap();
                        (
                            st.config.cookies_from_browser.trim().to_string(),
                            st.browser_ok,
                        )
                    };
                    if !browser.is_empty() && browser_ok != Some(false) && has_ck && attempt < tries
                    {
                        {
                            let mut st = self.state.lock().unwrap();
                            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                                job.status = JobStatus::Waiting;
                                job.phase = format!(
                                    "listagem vazia — recopiando cookies do {browser} ({attempt}/{tries})"
                                );
                                job.error = Some(format!(
                                    "a listagem voltou vazia; recopiei os cookies do {browser} e vou tentar de novo"
                                ));
                                self.save_jobs_locked(&st);
                            }
                        }
                        self.emit_snapshot();
                        self.preflight(job_id, &gdown).await;
                        self.sleep_interruptible(job_id, (wait_secs / 3).max(3)).await;
                        continue;
                    }

                    {
                        let mut st = self.state.lock().unwrap();
                        let browser_ok = st.browser_ok;
                        if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                            job.status = JobStatus::Error;
                            job.phase = "o Drive não devolveu a lista de arquivos".to_string();
                            let motivo = job.listing_error.clone();
                            let dica = if !has_ck {
                                " Se a pasta é privada, marque \"usar cookies salvos da minha conta\" (ou clique no botão do gdown-click no Brave) — link público não precisa de cookies."
                            } else if browser_ok == Some(false)
                                || motivo
                                    .as_deref()
                                    .unwrap_or("")
                                    .contains("Failed to import cookies")
                            {
                                " O app não consegue ler os cookies do Brave (o macOS bloqueia processos abertos pelo Finder/LaunchServices): clique no botão do gdown-click no Brave com a pasta aberta."
                            } else if browser_ok == Some(true) {
                                " Recopiei os cookies do navegador e a lista continuou vazia; aguarde alguns minutos antes de tentar de novo."
                            } else {
                                " Os cookies podem estar velhos: reenvie pelo botão da extensão no navegador."
                            };
                            let exp_str = expected
                                .map(|n| n.to_string())
                                .unwrap_or_else(|| "?".to_string());
                            let detalhe = motivo
                                .map(|m| format!(" Detalhe do gdown: {m}"))
                                .unwrap_or_default();
                            job.error = Some(format!(
                                "a listagem da pasta voltou vazia (0 de {exp_str} arquivos).{dica}{detalhe}"
                            ));
                            job.finished_at = Some(now_secs());
                            self.save_jobs_locked(&st);
                        }
                    }
                    self.emit_snapshot();
                    return;
                }

                if let Some(exp) = expected {
                    if processed < exp {
                        {
                            let mut st = self.state.lock().unwrap();
                            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                                job.error = Some(format!(
                                    "o gdown parou em {processed} de {exp} arquivos (listagem incompleta do Drive)"
                                ));
                            }
                        }
                        if attempt < tries {
                            {
                                let mut st = self.state.lock().unwrap();
                                if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                                    job.status = JobStatus::Waiting;
                                    job.phase = format!(
                                        "listagem incompleta — tentando de novo em {wait_secs}s ({}/{tries})",
                                        attempt + 1
                                    );
                                    self.save_jobs_locked(&st);
                                }
                            }
                            self.emit_snapshot();
                            self.sleep_interruptible(job_id, wait_secs).await;
                            continue;
                        }
                        {
                            let mut st = self.state.lock().unwrap();
                            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                                job.status = JobStatus::Error;
                                job.phase = format!("listagem incompleta depois de {attempt} tentativas");
                                job.finished_at = Some(now_secs());
                                self.save_jobs_locked(&st);
                            }
                        }
                        self.emit_snapshot();
                        return;
                    }
                }

                {
                    let mut st = self.state.lock().unwrap();
                    let mut done_name: Option<String> = None;
                    if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                        job.status = JobStatus::Done;
                        job.percent = 100.0;
                        job.file_percent = Some(100.0);
                        job.speed = None;
                        job.eta = None;
                        job.phase = "concluído".to_string();
                        job.finished_at = Some(now_secs());
                        if let Some(tot) = job.total_files {
                            job.done_files = tot;
                        }
                        finalize_job_bytes(job);
                        job.error = None;
                        done_name = Some(job.name.clone());
                    }
                    if let Some(jname) = done_name {
                        st.push_log(job_id, &jname, "Download completed", now_secs());
                    }
                    self.save_jobs_locked(&st);
                }
                self.emit_snapshot();
                return;
            }

            // Reading cookies from the browser profile was refused (macOS blocks other apps'
            // data without Full Disk Access). Retrying can never fix this, so fail right away
            // with an actionable message instead of burning every attempt.
            if error_now
                .as_deref()
                .map(|e| e.contains("Failed to import cookies"))
                .unwrap_or(false)
            {
                let detail = error_now.clone().unwrap_or_default();
                let browser_label = if job_browser.trim().is_empty() {
                    "navegador".to_string()
                } else {
                    job_browser.trim().to_string()
                };
                {
                    let mut st = self.state.lock().unwrap();
                    let mut jname: Option<String> = None;
                    if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                        job.status = JobStatus::Error;
                        job.phase = "sem acesso aos cookies do navegador".to_string();
                        job.error = Some(format!(
                            "Não consegui ler os cookies do {browser_label}: o macOS bloqueou o acesso à pasta do navegador. \
                             Em Ajustes → Permissões, conceda Acesso Total ao Disco ao gdown-click e reinicie o app \
                             (ou envie o link pela extensão, que já manda cookies atualizados). Detalhe: {detail}"
                        ));
                        job.finished_at = Some(now_secs());
                        jname = Some(job.name.clone());
                    }
                    if let Some(n) = jname {
                        st.push_log(
                            job_id,
                            &n,
                            "Error: sem permissão para ler os cookies do navegador (Acesso Total ao Disco)",
                            now_secs(),
                        );
                    }
                    self.save_jobs_locked(&st);
                }
                self.emit_snapshot();
                return;
            }

            let is_404 = error_now
                .as_deref()
                .map(|e| e.contains("status code 404"))
                .unwrap_or(false);
            let is_initial_403 = processed == 0
                && error_now
                    .as_deref()
                    .map(|e| {
                        e.contains("status code 403")
                            || e.contains("Cannot retrieve the public link")
                            || e.contains("Access denied with the following error")
                    })
                    .unwrap_or(false);

            if is_404 || is_initial_403 {
                let detail = error_now.clone().unwrap_or_default();
                let (phase_msg, user_msg, log_msg) = if is_404 {
                    (
                        "não encontrado no Drive (404)".to_string(),
                        format!(
                            "Pasta ou arquivo não encontrado no Google Drive (HTTP 404). \
                             Verifique se o link está correto ou se o item foi movido para a lixeira. \
                             Detalhe: {detail}"
                        ),
                        "Error: item não encontrado no Google Drive (HTTP 404)",
                    )
                } else if !has_ck && job_browser.trim().is_empty() {
                    (
                        "acesso negado pelo Drive (403)".to_string(),
                        format!(
                            "Acesso negado pelo Google Drive (HTTP 403). \
                             Se o link é privado, envie pelo botão da extensão no navegador \
                             ou marque \"Pasta privada (usar cookies)\". Detalhe: {detail}"
                        ),
                        "Error: acesso negado pelo Google Drive (HTTP 403 — sem cookies)",
                    )
                } else {
                    (
                        "acesso negado pelo Drive (403)".to_string(),
                        format!(
                            "Acesso negado pelo Google Drive (HTTP 403): nenhuma das contas Google \
                             logadas nos cookies tem permissão para abrir este link (ou o Drive \
                             limitou temporariamente os acessos). Confira no navegador qual conta \
                             tem acesso e reenvie pela extensão. Detalhe: {detail}"
                        ),
                        "Error: acesso negado pelo Google Drive (HTTP 403)",
                    )
                };
                {
                    let mut st = self.state.lock().unwrap();
                    let mut jname: Option<String> = None;
                    if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                        job.status = JobStatus::Error;
                        job.phase = phase_msg;
                        job.error = Some(user_msg);
                        job.finished_at = Some(now_secs());
                        jname = Some(job.name.clone());
                    }
                    if let Some(n) = jname {
                        st.push_log(job_id, &n, log_msg, now_secs());
                    }
                    self.save_jobs_locked(&st);
                }
                self.emit_snapshot();
                return;
            }

            // Failed attempt
            {
                let mut st = self.state.lock().unwrap();
                if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.error = Some(error_now.unwrap_or_else(|| format!("gdown saiu com código {rc}")));
                }
            }
            if attempt < tries && !self.is_stopped() {
                {
                    let mut st = self.state.lock().unwrap();
                    if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                        job.status = JobStatus::Waiting;
                        job.phase = format!(
                            "conexão caiu — tentando de novo em {wait_secs}s ({}/{tries})",
                            attempt + 1
                        );
                        self.save_jobs_locked(&st);
                    }
                }
                self.emit_snapshot();
                self.sleep_interruptible(job_id, wait_secs).await;
                continue;
            }

            {
                let mut st = self.state.lock().unwrap();
                if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.status = JobStatus::Error;
                    job.phase = format!("falhou após {attempt} tentativa(s)");
                    job.finished_at = Some(now_secs());
                    self.save_jobs_locked(&st);
                }
            }
            self.emit_snapshot();
            return;
        }
    }

    async fn sleep_interruptible(&self, job_id: &str, seconds: u64) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
        loop {
            if self.is_stopped() || tokio::time::Instant::now() >= deadline {
                return;
            }
            let (stop_wait, is_paused) = {
                let st = self.state.lock().unwrap();
                match st.jobs.iter().find(|j| j.id == job_id) {
                    Some(j) => (j.cancel || j.restart, j.paused),
                    None => (true, false),
                }
            };
            if stop_wait {
                return;
            }
            if is_paused {
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            }
            tokio::select! {
                _ = self.wake.notified() => {}
                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
            }
        }
    }

    async fn preflight(&self, job_id: &str, gdown: &Path) {
        let (raw_url, needs_title, mode, dest, log_path, ck, job_browser, cfg_browser) = {
            let st = self.state.lock().unwrap();
            let Some(job) = st.jobs.iter().find(|j| j.id == job_id) else {
                return;
            };
            let needs_title = job.name.is_empty()
                || job.name.starts_with("Pasta do Drive")
                || job.name.starts_with("Arquivo do Drive");
            let ck = job
                .cookie_file
                .as_ref()
                .filter(|p| Path::new(p).is_file())
                .cloned();
            (
                job.url.clone(),
                needs_title,
                job.mode,
                job.dest.clone(),
                job.log_path.clone(),
                ck,
                job.cookies_from_browser.clone().unwrap_or_default(),
                st.config.cookies_from_browser.trim().to_string(),
            )
        };

        let url = normalize_drive_url(&raw_url);
        if url != raw_url {
            let mut st = self.state.lock().unwrap();
            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                job.url = url.clone();
                self.save_jobs_locked(&st);
            }
        }

        if needs_title {
            if let Some(title) = fetch_title(&url).await {
                {
                    let mut st = self.state.lock().unwrap();
                    if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                        job.name = title;
                        self.save_jobs_locked(&st);
                    }
                }
                self.emit_snapshot();
            }
        }

        {
            let mut st = self.state.lock().unwrap();
            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                job.phase = "listando arquivos".to_string();
            }
        }
        self.emit_snapshot();

        let browser = if !job_browser.trim().is_empty() {
            job_browser.trim().to_string()
        } else {
            cfg_browser
        };

        let jb_opt = if job_browser.trim().is_empty() {
            None
        } else {
            Some(job_browser.trim().to_string())
        };

        let (mut files, mut text, browser_ok_update) = self
            .run_listing(gdown, &url, mode, &dest, &log_path, ck.as_deref(), jb_opt.as_deref())
            .await;

        let cur_browser_ok = {
            let mut st = self.state.lock().unwrap();
            if let Some(b) = browser_ok_update {
                st.browser_ok = Some(b);
            }
            st.browser_ok
        };

        if files.is_empty()
            && ck.is_some()
            && !browser.is_empty()
            && cur_browser_ok != Some(false)
        {
            let (f2, t2, b2) = self
                .run_listing(gdown, &url, mode, &dest, &log_path, ck.as_deref(), Some(&browser))
                .await;
            files = f2;
            text = t2;
            if let Some(b) = b2 {
                self.state.lock().unwrap().browser_ok = Some(b);
            }
        }

        {
            let mut st = self.state.lock().unwrap();
            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                if !files.is_empty() {
                    job.total_files = Some(files.len() as u32);
                    job.listing_error = None;
                } else {
                    job.listing_error = first_line(&text, 200);
                }
                self.save_jobs_locked(&st);
            }
        }
        self.emit_snapshot();
    }

    async fn run_listing(
        &self,
        gdown: &Path,
        url: &str,
        mode: DriveKind,
        dest: &str,
        log_path: &str,
        ck: Option<&str>,
        from_browser: Option<&str>,
    ) -> (Vec<Value>, String, Option<bool>) {
        let mut args = vec![
            url.to_string(),
            "--json".to_string(),
            "--timeout".to_string(),
            "60".to_string(),
        ];
        if mode == DriveKind::Folder {
            args.push("--folder".to_string());
        }
        if let Some(c) = ck {
            args.push("--cookies".to_string());
            args.push(c.to_string());
        } else if from_browser.is_none() {
            args.push("--no-cookies".to_string());
        }
        if let Some(br) = from_browser {
            args.push("--cookies-from-browser".to_string());
            args.push(br.to_string());
        }

        if let Ok(mut fh) = OpenOptions::new().create(true).append(true).open(log_path) {
            let _ = writeln!(fh, "\n--- pré-checagem: {} {}", gdown.display(), args.join(" "));
        }

        let log_buf = PathBuf::from(log_path);
        let has_from_browser = from_browser.is_some();

        let mut cmd = tokio::process::Command::new(gdown);
        cmd.args(&args)
            .current_dir(dest)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        if let Some(shim) = self.pyshim_dir() {
            cmd.env("PYTHONPATH", crate::pyshim::prepend_pythonpath(&shim));
        }

        let output_res = match cmd.spawn() {
            Ok(child) => {
                match tokio::time::timeout(Duration::from_secs(75), child.wait_with_output()).await
                {
                    Ok(res) => res,
                    Err(_) => {
                        let msg =
                            "pré-checagem expirou (o navegador ou o chaveiro do macOS não respondeu)"
                                .to_string();
                        if let Ok(mut fh) =
                            OpenOptions::new().create(true).append(true).open(&log_buf)
                        {
                            let _ = writeln!(fh, "--- {msg}\n");
                        }
                        return (
                            Vec::new(),
                            msg,
                            if has_from_browser { Some(false) } else { None },
                        );
                    }
                }
            }
            Err(exc) => Err(exc),
        };

        match output_res {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
                let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
                let text = format!("{stdout}{stderr}");
                let browser_ok = if has_from_browser {
                    if text.contains("Failed to import cookies") {
                        Some(false)
                    } else if stderr.contains("Saved") && stderr.contains("cookies from") {
                        Some(true)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Ok(mut fh) = OpenOptions::new().create(true).append(true).open(&log_buf) {
                    let tail: String = text
                        .chars()
                        .rev()
                        .take(3000)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect();
                    let _ = writeln!(
                        fh,
                        "--- saída da pré-checagem (rc={:?}):\n{}\n",
                        out.status.code(),
                        tail
                    );
                }
                let mut files = Vec::new();
                if let (Some(start), Some(end)) = (stdout.find('['), stdout.rfind(']')) {
                    if end > start {
                        if let Ok(Value::Array(items)) =
                            serde_json::from_str::<Value>(&stdout[start..=end])
                        {
                            files = items
                                .into_iter()
                                .filter(|i| {
                                    i.as_object()
                                        .and_then(|o| o.get("path"))
                                        .and_then(|v| v.as_str())
                                        .map(|s| !s.is_empty())
                                        .unwrap_or(false)
                                })
                                .collect();
                        }
                    }
                }
                (files, text, browser_ok)
            }
            Err(exc) => (Vec::new(), format!("pré-checagem falhou: {exc}"), None),
        }
    }

    async fn pump_log(
        &self,
        job_id: &str,
        log_path: &str,
        proc_arc: &Arc<StdMutex<ActiveProcess>>,
        start_pos: u64,
    ) -> Option<i32> {
        let mut pos = start_pos;
        let mut buf: Vec<u8> = Vec::new();

        let feed = |buf: &mut Vec<u8>, chunk: &[u8]| {
            buf.extend_from_slice(chunk);
            if buf.len() > 300_000 {
                let drop_len = buf.len() - 150_000;
                buf.drain(..drop_len);
            }
            let mut lines = Vec::new();
            let mut start = 0;
            for (i, &b) in buf.iter().enumerate() {
                if b == b'\r' || b == b'\n' {
                    if i > start {
                        let s = String::from_utf8_lossy(&buf[start..i]).trim().to_string();
                        if !s.is_empty() {
                            lines.push(s);
                        }
                    }
                    start = i + 1;
                }
            }
            if start > 0 {
                buf.drain(..start);
            }
            if !lines.is_empty() {
                let ts = now_secs();
                let mut st = self.state.lock().unwrap();
                let mut job_name_opt: Option<String> = None;
                if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                    for line in &lines {
                        handle_line(job, line);
                    }
                    job_name_opt = Some(job.name.clone());
                }
                if let Some(jname) = job_name_opt {
                    for line in lines {
                        st.push_log(job_id, &jname, &line, ts);
                    }
                }
                drop(st);
                self.emit_snapshot();
            }
        };

        let exit_code: i32;
        loop {
            if self.is_stopped() {
                return None;
            }
            if let Ok(chunk) = read_chunk_from(Path::new(log_path), pos) {
                if !chunk.is_empty() {
                    pos += chunk.len() as u64;
                    feed(&mut buf, &chunk);
                }
            }
            let polled = proc_arc.lock().unwrap().try_poll();
            if let Some(rc) = polled {
                if let Ok(rest) = read_chunk_from(Path::new(log_path), pos) {
                    if !rest.is_empty() {
                        feed(&mut buf, &rest);
                    }
                }
                exit_code = rc;
                break;
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }

        let tail = String::from_utf8_lossy(&buf).trim().to_string();
        {
            let mut st = self.state.lock().unwrap();
            let mut jname_opt: Option<String> = None;
            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                if !tail.is_empty() {
                    handle_line(job, &tail);
                    jname_opt = Some(job.name.clone());
                }
                if job.active_path.is_some() && job.file_percent.is_some() {
                    job.file_percent = Some(100.0);
                }
            }
            if let Some(jname) = jname_opt {
                st.push_log(job_id, &jname, &tail, now_secs());
            }
        }
        self.emit_snapshot();
        Some(exit_code)
    }

    async fn watch_orphan(
        self: Arc<Self>,
        job_id: String,
        log_path: String,
        proc_arc: Arc<StdMutex<ActiveProcess>>,
    ) {
        let size = fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);
        let start_pos = size.saturating_sub(4000);
        let rc_opt = self.pump_log(&job_id, &log_path, &proc_arc, start_pos).await;
        if rc_opt.is_none() || self.is_stopped() {
            return;
        }

        let mut should_wake = false;
        {
            let mut st = self.state.lock().unwrap();
            let same_proc = st
                .procs
                .get(&job_id)
                .map(|p| Arc::ptr_eq(p, &proc_arc))
                .unwrap_or(false);
            if same_proc {
                st.procs.remove(&job_id);
            }
            if let Some(job) = st.jobs.iter_mut().find(|j| j.id == job_id) {
                job.adopted = false;
                job.tracking = None;
                if job.cancel {
                    job.status = JobStatus::Canceled;
                    job.phase = "cancelado".to_string();
                    job.finished_at = Some(now_secs());
                } else if job.restart {
                    job.restart = false;
                    job.attempts = 0;
                    job.status = JobStatus::Queued;
                    job.phase = "na fila".to_string();
                    should_wake = true;
                } else if job.paused {
                    job.status = JobStatus::Paused;
                    job.phase = "pausado".to_string();
                } else {
                    let tail = read_file_tail(Path::new(&log_path), 3000).unwrap_or_default();
                    if tail.contains("Download completed") || tail.contains("=== OK") {
                        job.status = JobStatus::Done;
                        job.percent = 100.0;
                        job.file_percent = Some(100.0);
                        job.phase = "concluído".to_string();
                        job.finished_at = Some(now_secs());
                        job.error = None;
                        if let Some(tot) = job.total_files {
                            job.done_files = tot;
                        }
                        finalize_job_bytes(job);
                    } else {
                        let err = tail
                            .lines()
                            .rev()
                            .map(str::trim)
                            .find(|s| {
                                !s.is_empty()
                                    && !s.starts_with("Skipping")
                                    && !s.starts_with("To:")
                                    && !s.starts_with("From")
                                    && !s.starts_with("Downloading")
                                    && !s.starts_with("Processing")
                                    && !s.starts_with("===")
                                    && !s.starts_with("0%")
                                    && !s.starts_with("10%")
                            })
                            .map(str::to_string);
                        job.status = JobStatus::Interrupted;
                        job.phase = "o gdown terminou sem o app acompanhar".to_string();
                        job.error = err;
                        job.finished_at = Some(now_secs());
                        job.pid = None;
                    }
                }
            }
            self.save_jobs_locked(&st);
        }
        if should_wake {
            self.wake.notify_waiters();
        }
        self.emit_snapshot();
    }
}

fn read_chunk_from(path: &Path, pos: u64) -> std::io::Result<Vec<u8>> {
    let mut fh = fs::File::open(path)?;
    fh.seek(SeekFrom::Start(pos))?;
    let mut buf = Vec::new();
    fh.read_to_end(&mut buf)?;
    Ok(buf)
}

fn read_file_tail(path: &Path, max_bytes: usize) -> std::io::Result<String> {
    let mut fh = fs::File::open(path)?;
    let len = fh.seek(SeekFrom::End(0))?;
    let start = len.saturating_sub(max_bytes as u64);
    fh.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::new();
    fh.read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf)
        .into_owned()
        .replace('\r', "\n"))
}

fn find_in_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{bin}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}
