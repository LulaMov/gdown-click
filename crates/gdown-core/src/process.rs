use std::fs::OpenOptions;
use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Spawns `gdown` detached in its own process group, writing stdout+stderr
/// directly to `log_path` (no pipe, so closing the app does not kill gdown).
pub fn spawn_gdown_detached(
    cmd: &Path,
    args: &[String],
    cwd: &Path,
    log_path: &Path,
    pyshim_dir: Option<&Path>,
) -> io::Result<Child> {
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let log_out = OpenOptions::new().create(true).append(true).open(log_path)?;
    let log_err = log_out.try_clone()?;

    let mut command = Command::new(cmd);
    command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_out))
        .stderr(Stdio::from(log_err));

    if let Some(shim) = pyshim_dir {
        command.env("PYTHONPATH", crate::pyshim::prepend_pythonpath(shim));
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }

    command.spawn()
}

#[cfg(unix)]
pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let res = unsafe { libc::kill(pid as libc::pid_t, 0) };
    if res == 0 {
        return true;
    }
    io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(not(unix))]
pub fn pid_alive(_pid: u32) -> bool {
    false
}

#[cfg(unix)]
pub fn is_process_running_non_zombie(pid: u32) -> bool {
    if !pid_alive(pid) {
        return false;
    }
    let Ok(output) = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
    else {
        return false;
    };
    let stat = String::from_utf8_lossy(&output.stdout);
    let trimmed = stat.trim();
    !trimmed.is_empty() && !trimmed.starts_with('Z')
}

#[cfg(not(unix))]
pub fn is_process_running_non_zombie(pid: u32) -> bool {
    pid_alive(pid)
}

#[cfg(unix)]
pub fn pid_is_job(pid: u32, url: &str) -> bool {
    if !pid_alive(pid) || url.is_empty() {
        return false;
    }
    let Ok(output) = Command::new("ps")
        .args(["-o", "stat=,command=", "-p", &pid.to_string()])
        .output()
    else {
        return false;
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let stat = trimmed.split_whitespace().next().unwrap_or("");
    if stat.starts_with('Z') {
        return false;
    }
    trimmed.contains("gdown") && trimmed.contains(url)
}

#[cfg(not(unix))]
pub fn pid_is_job(_pid: u32, _url: &str) -> bool {
    false
}

#[cfg(unix)]
pub fn find_orphan_pid(url: &str) -> Option<u32> {
    if url.len() < 10 {
        return None;
    }
    let output = Command::new("pgrep")
        .args(["-f", url])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    for tok in text.split_whitespace() {
        if let Ok(pid) = tok.parse::<u32>() {
            if pid_is_job(pid, url) {
                return Some(pid);
            }
        }
    }
    None
}

#[cfg(not(unix))]
pub fn find_orphan_pid(_url: &str) -> Option<u32> {
    None
}

#[cfg(unix)]
pub fn pause_group(pid: u32) {
    if pid > 0 {
        unsafe {
            libc::kill(-(pid as libc::pid_t), libc::SIGSTOP);
        }
    }
}

#[cfg(not(unix))]
pub fn pause_group(_pid: u32) {
    // Windows does not support SIGSTOP on process groups; pause falls back to cancel/resume via --continue.
}

#[cfg(unix)]
pub fn resume_group(pid: u32) {
    if pid > 0 {
        unsafe {
            libc::kill(-(pid as libc::pid_t), libc::SIGCONT);
        }
    }
}

#[cfg(not(unix))]
pub fn resume_group(_pid: u32) {}

pub enum ActiveProcess {
    Owned(Child),
    Orphan(u32),
}

impl ActiveProcess {
    pub fn pid(&self) -> u32 {
        match self {
            ActiveProcess::Owned(c) => c.id(),
            ActiveProcess::Orphan(pid) => *pid,
        }
    }

    pub fn try_poll(&mut self) -> Option<i32> {
        match self {
            ActiveProcess::Owned(child) => match child.try_wait() {
                Ok(Some(status)) => Some(status.code().unwrap_or(-1)),
                Ok(None) => None,
                Err(_) => Some(-1),
            },
            ActiveProcess::Orphan(pid) => {
                if is_process_running_non_zombie(*pid) {
                    None
                } else {
                    Some(0)
                }
            }
        }
    }

    pub fn terminate_gracefully(&mut self, grace: Duration) {
        let pid = self.pid();
        if self.try_poll().is_some() {
            return;
        }
        #[cfg(unix)]
        {
            unsafe {
                libc::kill(-(pid as libc::pid_t), libc::SIGCONT);
                libc::kill(-(pid as libc::pid_t), libc::SIGTERM);
            }
            let start = Instant::now();
            while self.try_poll().is_none() && start.elapsed() < grace {
                std::thread::sleep(Duration::from_millis(50));
            }
            if self.try_poll().is_none() {
                unsafe {
                    libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
                }
                if let ActiveProcess::Owned(child) = self {
                    let _ = child.wait();
                }
            }
        }
        #[cfg(not(unix))]
        {
            let _ = grace;
            if let ActiveProcess::Owned(child) = self {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}
