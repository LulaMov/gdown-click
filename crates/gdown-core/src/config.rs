use crate::models::{Config, CoreError, Job};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub config_path: PathBuf,
    pub jobs_path: PathBuf,
    pub log_dir: PathBuf,
    pub cookie_dir: PathBuf,
}

impl AppPaths {
    pub fn from_dir(dir: PathBuf) -> Self {
        Self {
            config_path: dir.join("config.json"),
            jobs_path: dir.join("jobs.json"),
            log_dir: dir.join("logs"),
            cookie_dir: dir.join("cookies"),
            config_dir: dir,
        }
    }

    pub fn resolve(override_dir: Option<PathBuf>) -> Self {
        if let Some(dir) = override_dir {
            return Self::from_dir(dir);
        }
        if let Ok(env_dir) = std::env::var("GDOWN_CLICK_HOME") {
            let trimmed = env_dir.trim();
            if !trimmed.is_empty() {
                return Self::from_dir(expand_tilde_path(trimmed));
            }
        }
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        Self::from_dir(home.join(".config").join("gdown-click"))
    }

    pub fn ensure_dirs(&self) -> Result<(), CoreError> {
        fs::create_dir_all(&self.config_dir)?;
        fs::create_dir_all(&self.log_dir)?;
        fs::create_dir_all(&self.cookie_dir)?;
        Ok(())
    }
}

pub fn expand_tilde(path: &str) -> String {
    expand_tilde_path(path).to_string_lossy().into_owned()
}

pub fn expand_tilde_path(path: &str) -> PathBuf {
    let trimmed = path.trim();
    if trimmed == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"));
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

pub fn atomic_write(path: &Path, text: &str, unix_mode: Option<u32>) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_name = format!(
        "{}.tmp.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);

    {
        let mut fh = fs::File::create(&tmp_path)?;
        fh.write_all(text.as_bytes())?;
        fh.sync_all()?;
    }

    #[cfg(unix)]
    if let Some(mode) = unix_mode {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = unix_mode;

    fs::rename(&tmp_path, path)?;
    Ok(())
}

pub fn load_config(paths: &AppPaths) -> Config {
    let mut cfg = Config::default();
    if let Ok(raw) = fs::read_to_string(&paths.config_path) {
        if let Ok(parsed) = serde_json::from_str::<Config>(&raw) {
            cfg = parsed;
        }
    }
    if cfg.destination.trim().is_empty() {
        cfg.destination = Config::default().destination;
    } else {
        cfg.destination = expand_tilde(&cfg.destination);
    }
    cfg.recent.clear();
    if cfg.tries == 0 {
        cfg.tries = 8;
    }
    if cfg.wait_secs == 0 {
        cfg.wait_secs = 10;
    }
    if cfg.timeout == 0 {
        cfg.timeout = 120;
    }
    if cfg.port == 0 {
        cfg.port = 8765;
    }
    cfg
}

pub fn save_config(paths: &AppPaths, cfg: &Config) -> Result<(), CoreError> {
    paths.ensure_dirs()?;
    let json = serde_json::to_string_pretty(cfg)?;
    atomic_write(&paths.config_path, &json, None)?;
    Ok(())
}

pub fn load_jobs(paths: &AppPaths) -> Vec<Job> {
    let Ok(raw) = fs::read_to_string(&paths.jobs_path) else {
        return Vec::new();
    };
    let Ok(jobs) = serde_json::from_str::<Vec<Job>>(&raw) else {
        return Vec::new();
    };
    jobs.into_iter().filter(|j| !j.id.is_empty()).collect()
}

pub fn save_jobs(paths: &AppPaths, jobs: &[Job]) -> Result<(), CoreError> {
    paths.ensure_dirs()?;
    let start = jobs.len().saturating_sub(40);
    let json = serde_json::to_string_pretty(&jobs[start..])?;
    atomic_write(&paths.jobs_path, &json, None)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn config_roundtrip_and_defaults() {
        let tmp = TempDir::new().unwrap();
        let paths = AppPaths::from_dir(tmp.path().to_path_buf());
        let mut cfg = load_config(&paths);
        assert_eq!(cfg.tries, 8);
        assert_eq!(cfg.port, 8765);
        assert!(cfg.focus_on_request);

        cfg.tries = 12;
        cfg.destination = "/tmp/my-downloads".to_string();
        save_config(&paths, &cfg).unwrap();

        let reloaded = load_config(&paths);
        assert_eq!(reloaded.tries, 12);
        assert_eq!(reloaded.destination, "/tmp/my-downloads");
    }

    #[test]
    fn partial_existing_config_deserializes_with_defaults() {
        let tmp = TempDir::new().unwrap();
        let paths = AppPaths::from_dir(tmp.path().to_path_buf());
        paths.ensure_dirs().unwrap();
        fs::write(
            &paths.config_path,
            r#"{"destination": "/tmp/custom", "port": 9000, "recent": ["/tmp/old1", "/tmp/old2"]}"#,
        )
        .unwrap();

        let cfg = load_config(&paths);
        assert_eq!(cfg.destination, "/tmp/custom");
        assert_eq!(cfg.port, 9000);
        assert_eq!(cfg.tries, 8);
        assert!(cfg.auto_resume);
        assert!(cfg.recent.is_empty(), "legacy recent history must be cleared");
    }
}
