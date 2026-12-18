use gdown_core::{AppPaths, ConfigPatch, DriveKind, JobAction, JobManager, JobStatus, NewJobRequest};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tempfile::TempDir;

fn fake_gdown_py_path() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("tests")
        .join("fake_gdown.py")
}

fn make_fake_gdown_wrapper(dir: &Path, step_delay: &str) -> PathBuf {
    make_fake_gdown_wrapper_env(dir, step_delay, "")
}

fn make_fake_gdown_wrapper_env(dir: &Path, step_delay: &str, extra_exports: &str) -> PathBuf {
    let py_script = fake_gdown_py_path();
    assert!(
        py_script.is_file(),
        "fake_gdown.py not found at {}",
        py_script.display()
    );
    let wrapper = dir.join("fake_gdown_wrapper");
    let content = format!(
        "#!/usr/bin/env bash\nexport FAKE_STEP_DELAY=\"{}\"\n{}\nexec python3 \"{}\" \"$@\"\n",
        step_delay,
        extra_exports,
        py_script.display()
    );
    fs::write(&wrapper, content).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    }
    wrapper
}

async fn wait_until<F>(timeout: Duration, mut cond: F)
where
    F: FnMut() -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out after {:?}", timeout);
}

#[tokio::test]
async fn test_folder_download_lifecycle() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let dest = tmp.path().join("dest");
    let wrapper = make_fake_gdown_wrapper(tmp.path(), "0.02");

    let paths = AppPaths::from_dir(home);
    let mgr = JobManager::new(paths, Some(wrapper));

    let (job, dup) = mgr
        .new_job(NewJobRequest {
            url: "https://drive.google.com/drive/folders/TESTFOLDER1234567890".to_string(),
            dest: Some(dest.to_string_lossy().into_owned()),
            title: Some("Pasta Teste".to_string()),
            cookies: None,
            mode: None,
            use_shared_cookies: false,
            cookies_from_browser: None,
        })
        .unwrap();
    assert!(!dup);

    let job_id = job.id.clone();
    wait_until(Duration::from_secs(15), || {
        let snap = mgr.snapshot();
        snap.jobs
            .iter()
            .find(|j| j.job.id == job_id)
            .map(|j| j.job.status == JobStatus::Done)
            .unwrap_or(false)
    })
    .await;

    let snap = mgr.snapshot();
    let finished = snap.jobs.iter().find(|j| j.job.id == job_id).unwrap();
    assert_eq!(finished.job.total_files, Some(5));
    assert_eq!(finished.job.done_files, 5);
    assert_eq!(finished.job.percent, 100.0);
    assert_eq!(finished.job.downloaded_bytes, 50_000_000);
    assert_eq!(finished.job.total_bytes, Some(50_000_000));
    assert_eq!(finished.job.remaining_bytes, Some(0));
    assert!(!finished.job.total_bytes_estimated);
    assert!(
        snap.config.recent.is_empty(),
        "must not record recent destination folders"
    );
    let ulog = mgr.unified_log();
    assert!(!ulog.is_empty());
    assert!(ulog.iter().any(|l| l.job_id == job_id && l.text.contains("Download completed")));
    assert!(dest.join("Pasta de Teste").join("foto1.CR2").is_file());
    assert!(dest
        .join("Pasta de Teste")
        .join("sub/pasta/video.mp4")
        .is_file());

    mgr.shutdown();
}

#[tokio::test]
async fn test_browser_cookie_import_failure_fails_fast() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let dest = tmp.path().join("dest");
    let wrapper = make_fake_gdown_wrapper_env(tmp.path(), "0.01", "export FAKE_COOKIE_FAIL=1");

    let paths = AppPaths::from_dir(home);
    let mgr = JobManager::new(paths, Some(wrapper));
    // default is 8 tries x 10s: a retry loop would blow the timeout below

    let (job, _) = mgr
        .new_job(NewJobRequest {
            url: "https://drive.google.com/drive/folders/COOKIEFAIL1234567890".to_string(),
            dest: Some(dest.to_string_lossy().into_owned()),
            title: Some("Private".to_string()),
            cookies: None,
            mode: None,
            use_shared_cookies: false,
            cookies_from_browser: Some("brave".to_string()),
        })
        .unwrap();
    let job_id = job.id.clone();

    wait_until(Duration::from_secs(8), || {
        mgr.snapshot()
            .jobs
            .iter()
            .find(|j| j.job.id == job_id)
            .map(|j| j.job.status == JobStatus::Error)
            .unwrap_or(false)
    })
    .await;

    let snap = mgr.snapshot();
    let failed = snap.jobs.iter().find(|j| j.job.id == job_id).unwrap();
    assert_eq!(failed.job.attempts, 1, "must not retry a permission failure");
    let err = failed.job.error.as_deref().unwrap_or("");
    assert!(err.contains("Acesso Total ao Disco"), "got: {err}");
    assert!(err.contains("brave"), "got: {err}");

    mgr.shutdown();
}

#[tokio::test]
async fn test_empty_listing_marked_error() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let dest = tmp.path().join("dest");
    let wrapper = make_fake_gdown_wrapper(tmp.path(), "0.01");

    let paths = AppPaths::from_dir(home);
    let mgr = JobManager::new(paths, Some(wrapper));
    mgr.update_config(ConfigPatch {
        tries: Some(1),
        wait_secs: Some(1),
        ..Default::default()
    });

    let (job, _) = mgr
        .new_job(NewJobRequest {
            url: "https://drive.google.com/drive/folders/EMPTYFOLDER1234567890".to_string(),
            dest: Some(dest.to_string_lossy().into_owned()),
            title: None,
            cookies: None,
            mode: None,
            use_shared_cookies: false,
            cookies_from_browser: None,
        })
        .unwrap();

    let job_id = job.id.clone();
    wait_until(Duration::from_secs(10), || {
        let snap = mgr.snapshot();
        snap.jobs
            .iter()
            .find(|j| j.job.id == job_id)
            .map(|j| matches!(j.job.status, JobStatus::Error | JobStatus::Done))
            .unwrap_or(false)
    })
    .await;

    let snap = mgr.snapshot();
    let ended = snap.jobs.iter().find(|j| j.job.id == job_id).unwrap();
    assert_eq!(ended.job.status, JobStatus::Error);
    assert!(ended
        .job
        .error
        .as_deref()
        .unwrap_or("")
        .contains("listagem da pasta voltou vazia"));

    mgr.shutdown();
}

#[tokio::test]
async fn test_pause_resume_and_cancel() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let dest = tmp.path().join("dest");
    let wrapper = make_fake_gdown_wrapper(tmp.path(), "0.08");

    let paths = AppPaths::from_dir(home);
    let mgr = JobManager::new(paths, Some(wrapper));

    let (job, _) = mgr
        .new_job(NewJobRequest {
            url: "https://drive.google.com/drive/folders/PAUSEFOLDER1234567890".to_string(),
            dest: Some(dest.to_string_lossy().into_owned()),
            title: Some("Pause Test".to_string()),
            cookies: None,
            mode: None,
            use_shared_cookies: false,
            cookies_from_browser: None,
        })
        .unwrap();
    let job_id = job.id.clone();

    // Wait until gdown is actively spawned (has a PID and is Running)
    wait_until(Duration::from_secs(10), || {
        let snap = mgr.snapshot();
        snap.jobs
            .iter()
            .find(|j| j.job.id == job_id)
            .map(|j| j.job.status == JobStatus::Running && j.job.pid.is_some())
            .unwrap_or(false)
    })
    .await;

    mgr.action(&job_id, JobAction::Pause).await.unwrap();
    let snap = mgr.snapshot();
    let paused = snap.jobs.iter().find(|j| j.job.id == job_id).unwrap();
    assert_eq!(paused.job.status, JobStatus::Paused);
    assert!(paused.job.paused);

    mgr.action(&job_id, JobAction::Resume).await.unwrap();
    let snap = mgr.snapshot();
    let resumed = snap.jobs.iter().find(|j| j.job.id == job_id).unwrap();
    assert_eq!(resumed.job.status, JobStatus::Running);
    assert!(!resumed.job.paused);

    mgr.action(&job_id, JobAction::Cancel).await.unwrap();
    wait_until(Duration::from_secs(10), || {
        let snap = mgr.snapshot();
        snap.jobs
            .iter()
            .find(|j| j.job.id == job_id)
            .map(|j| j.job.status == JobStatus::Canceled)
            .unwrap_or(false)
    })
    .await;

    mgr.shutdown();
}

#[tokio::test]
async fn test_orphan_process_adoption() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let dest = tmp.path().join("dest");
    let wrapper = make_fake_gdown_wrapper(tmp.path(), "0.08");

    let paths1 = AppPaths::from_dir(home.clone());
    let mgr1 = JobManager::new(paths1, Some(wrapper.clone()));

    let (job, _) = mgr1
        .new_job(NewJobRequest {
            url: "https://drive.google.com/drive/folders/ADOPTFOLDER1234567890".to_string(),
            dest: Some(dest.to_string_lossy().into_owned()),
            title: Some("Adopt Test".to_string()),
            cookies: None,
            mode: None,
            use_shared_cookies: false,
            cookies_from_browser: None,
        })
        .unwrap();
    let job_id = job.id.clone();

    // Wait until gdown process is running and emitting progress
    wait_until(Duration::from_secs(10), || {
        let snap = mgr1.snapshot();
        snap.jobs
            .iter()
            .find(|j| j.job.id == job_id)
            .map(|j| {
                j.job.status == JobStatus::Running
                    && j.job.pid.is_some()
                    && j.job.percent > 0.0
            })
            .unwrap_or(false)
    })
    .await;

    let original_pid = mgr1
        .snapshot()
        .jobs
        .iter()
        .find(|j| j.job.id == job_id)
        .unwrap()
        .job
        .pid
        .unwrap();

    // Shut down mgr1 without killing the running gdown process
    mgr1.shutdown();
    drop(mgr1);

    // Launch a fresh JobManager pointing at the same config dir
    let paths2 = AppPaths::from_dir(home);
    let mgr2 = JobManager::new(paths2, Some(wrapper));

    {
        let snap = mgr2.snapshot();
        let adopted = snap.jobs.iter().find(|j| j.job.id == job_id).unwrap();
        assert_eq!(adopted.job.status, JobStatus::Running);
        assert_eq!(adopted.job.pid, Some(original_pid));
        assert_eq!(adopted.job.tracking.as_deref(), Some("log"));
    }

    // Wait for the adopted process to complete
    wait_until(Duration::from_secs(20), || {
        let snap = mgr2.snapshot();
        snap.jobs
            .iter()
            .find(|j| j.job.id == job_id)
            .map(|j| j.job.status == JobStatus::Done)
            .unwrap_or(false)
    })
    .await;

    assert!(dest.join("Pasta de Teste").join("img_0002.CR2").is_file());
    mgr2.shutdown();
}

#[tokio::test]
async fn test_manual_job_title_fetch_with_subscriber_does_not_deadlock() {
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let body = "<html><head><title>Meu Drive Teste - Google Drive</title></head><body></body></html>";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let dest = tmp.path().join("dest");
    let wrapper = make_fake_gdown_wrapper(tmp.path(), "0.01");

    let paths = AppPaths::from_dir(home);
    let mgr = JobManager::new(paths, Some(wrapper));
    // Subscribing ensures emit_snapshot() actually invokes snapshot() -> gdown_command().
    let _rx = mgr.subscribe();

    let (job, _) = mgr
        .new_job(NewJobRequest {
            url: format!("http://127.0.0.1:{port}/drive/folders/TITLETEST1234567890"),
            dest: Some(dest.to_string_lossy().into_owned()),
            title: None,
            cookies: None,
            mode: Some(DriveKind::Folder),
            use_shared_cookies: false,
            cookies_from_browser: Some("brave".to_string()),
        })
        .unwrap();
    let job_id = job.id.clone();

    wait_until(Duration::from_secs(10), || {
        mgr.snapshot()
            .jobs
            .iter()
            .find(|j| j.job.id == job_id)
            .map(|j| j.job.status == JobStatus::Done)
            .unwrap_or(false)
    })
    .await;

    let snap = mgr.snapshot();
    let done = snap.jobs.iter().find(|j| j.job.id == job_id).unwrap();
    assert_eq!(done.job.name, "Meu Drive Teste");
    assert_eq!(done.job.status, JobStatus::Done);

    let _ = server.await;
    mgr.shutdown();
}

#[tokio::test]
async fn test_folder_403_fails_fast_with_clear_error_instead_of_exit_code_1() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    let dest = tmp.path().join("dest");
    let wrapper = make_fake_gdown_wrapper(tmp.path(), "0.01");

    let paths = AppPaths::from_dir(home);
    let mgr = JobManager::new(paths, Some(wrapper));
    // Default is 8 tries x 10s: retrying a 403 would blow the 8s timeout below.

    let (job, _) = mgr
        .new_job(NewJobRequest {
            url: "https://drive.google.com/drive/u/5/folders/FORBIDDEN4031234567890".to_string(),
            dest: Some(dest.to_string_lossy().into_owned()),
            title: Some("Pasta Restrita".to_string()),
            cookies: None,
            mode: None,
            use_shared_cookies: false,
            cookies_from_browser: None,
        })
        .unwrap();
    let job_id = job.id.clone();

    wait_until(Duration::from_secs(8), || {
        mgr.snapshot()
            .jobs
            .iter()
            .find(|j| j.job.id == job_id)
            .map(|j| j.job.status == JobStatus::Error)
            .unwrap_or(false)
    })
    .await;

    let snap = mgr.snapshot();
    let failed = snap.jobs.iter().find(|j| j.job.id == job_id).unwrap();
    assert_eq!(failed.job.attempts, 1, "must not retry a deterministic 403 error");
    let err = failed.job.error.as_deref().unwrap_or("");
    assert!(!err.contains("saiu com código 1"), "must not fall back to generic exit code 1, got: {err}");
    assert!(err.contains("403"), "must surface 403 status, got: {err}");

    mgr.shutdown();
}

#[test]
fn test_pyshim_handles_multiaccount_authuser_and_meta_refresh() {
    let tmp = TempDir::new().unwrap();
    let shim_dir = gdown_core::pyshim::ensure_pyshim(tmp.path()).unwrap();
    assert!(shim_dir.join("sitecustomize.py").is_file());

    let py = [
        "/Users/luizhenrique/.local/share/gdown-gui/venv/bin/python",
        "/Users/luizhenrique/.local/share/gdown-click/venv/bin/python",
        "python3",
    ]
        .iter()
        .find(|p| Path::new(p).is_file() || *p == &"python3")
        .copied()
        .unwrap();

    let script = r#"
import sys, types, urllib.parse

# Verify sitecustomize loaded and installed the MetaPathFinder
import sitecustomize as sc

assert sc._extract_authuser_from_url("https://drive.google.com/drive/folders/abc?authuser=5") == 5
assert sc._extract_authuser_from_url("https://drive.google.com/drive/u/3/folders/abc") == 3
assert sc._add_authuser_param("https://drive.google.com/uc?id=xyz", 5) == "https://drive.google.com/uc?id=xyz&authuser=5"
assert sc._add_authuser_param("https://docs.google.com/document/d/xyz/export?format=docx", 2) == "https://docs.google.com/document/d/xyz/export?format=docx&authuser=2"

# Simulate meta-refresh chain + multi-account 403 -> authuser=5 discovery
class FakeResp:
    def __init__(self, status_code, url, text, headers=None):
        self.status_code = status_code
        self.url = url
        self.text = text
        self.headers = headers or {"Content-Type": "text/html; charset=utf-8"}

class FakeSess:
    def __init__(self):
        self.cookies = {"SID": "1"}
        self.calls = []
    def get(self, url, verify=True, timeout=None):
        self.calls.append(url)
        if "/u/5/embeddedfolderview" in url and "step=2" not in url:
            return FakeResp(
                200,
                url,
                '<html><head><title>Redirecting...</title><meta http-equiv="refresh" content="0; url=https://drive.google.com/u/5/embeddedfolderview?id=F1&amp;step=2"></head></html>',
            )
        if "/u/5/embeddedfolderview" in url and "step=2" in url:
            return FakeResp(
                200,
                url,
                '<html><head><title>17-12-26</title></head><body><a href="https://drive.google.com/file/d/1KpIcmb3FFuS660Fih2vnc7SArYB5wQkw/view">C1839.MP4</a></body></html>',
            )
        return FakeResp(403, url, "<html><head><title>Acesso negado</title></head></html>")

# Test _follow_meta_refresh + auto-probe via fake gdown.download_folder module
fake_df = types.ModuleType("gdown.download_folder")
class FakeDownloadError(Exception):
    pass
class FakeGDriveFile:
    TYPE_FOLDER = "application/vnd.google-apps.folder"
fake_df.download_folder = lambda *a, **kw: None
fake_df.DownloadError = FakeDownloadError
fake_df._parse_google_drive_folder_id = lambda url: None
fake_df._GoogleDriveFile = FakeGDriveFile

sc._patch_download_folder_module(fake_df)
sess = FakeSess()
folder_name, children = fake_df._parse_embedded_folder_view(
    sess=sess, folder_id="F1", verify=True, timeout=10
)
assert folder_name == "17-12-26", f"unexpected folder_name: {folder_name}"
assert len(children) == 1 and children[0][1] == "C1839.MP4", f"unexpected children: {children}"
assert sc._ACTIVE_AUTHUSER.get() == 5, f"expected active authuser 5, got {sc._ACTIVE_AUTHUSER.get()}"
print("PYSHIM_OK")
"#;

    let out = std::process::Command::new(py)
        .env("PYTHONPATH", &shim_dir)
        .args(["-c", script])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stdout.contains("PYSHIM_OK"),
        "pyshim test failed: stdout={stdout}, stderr={stderr}"
    );
}
