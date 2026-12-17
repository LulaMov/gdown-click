use crate::models::{DriveKind, Job};
use regex::Regex;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

fn size_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^([\d.]+)\s*([kMGTP]?)B?$").unwrap())
}

fn tqdm_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // O gdown usa tqdm com `unit_scale=True` e sem `unit`, então os tamanhos saem
        // sem o sufixo "B" ("524k/3.42G", "1.81G"). O "B" final é opcional para aceitar
        // as duas formas (o `--json` e os testes usam "5.00MB").
        Regex::new(
            r"(?:(?P<pct>\d{1,3})%\|[^|]*\|\s*)?(?P<size>[\d.]+[kMGTP]?B?)(?:/(?P<total>[\d.]+[kMGTP]?B?))?\s*\[(?P<elapsed>[\d:]+)(?:<(?P<eta>[\d:]+))?,\s*(?P<speed>[^\],]+)\]"
        ).unwrap()
    })
}

pub fn is_tqdm_progress_line(line: &str) -> bool {
    (line.contains('%') || line.contains('/') || line.contains("B/s")) && tqdm_re().is_match(line)
}

/// `'26.7M'` / `'1.2GB'` / `'524k'` -> bytes (tqdm uses SI prefixes for kB/MB).
pub fn parse_size(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let caps = size_re().captures(trimmed)?;
    let val: f64 = caps.get(1)?.as_str().parse().ok()?;
    let prefix = caps
        .get(2)
        .map(|m| m.as_str().to_uppercase())
        .unwrap_or_default();
    let mult = match prefix.as_str() {
        "K" => 1000.0,
        "M" => 1000.0_f64.powi(2),
        "G" => 1000.0_f64.powi(3),
        "T" => 1000.0_f64.powi(4),
        "P" => 1000.0_f64.powi(5),
        _ => 1.0,
    };
    Some(val * mult)
}

pub fn human_size(mut n: f64) -> String {
    if !n.is_finite() || n < 0.0 {
        return String::new();
    }
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if n < 1000.0 || unit == "TB" {
            return if unit == "B" {
                format!("{} {}", n as u64, unit)
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= 1000.0;
    }
    String::new()
}

pub fn first_line(text: &str, limit: usize) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty()
            && !trimmed.starts_with("Using cookies")
            && !trimmed.starts_with("warning:")
        {
            return Some(trimmed.chars().take(limit).collect());
        }
    }
    None
}

fn disk_file_len(path: &str) -> u64 {
    if path.is_empty() {
        return 0;
    }
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn fold_active_file_into_completed(job: &mut Job) {
    if let Some(prev) = job.active_path.take() {
        let prev_bytes = job
            .file_total_bytes
            .or(job.file_downloaded_bytes)
            .unwrap_or_else(|| disk_file_len(&prev));
        job.completed_bytes = job.completed_bytes.saturating_add(prev_bytes);
    }
    job.file_downloaded_bytes = None;
    job.file_total_bytes = None;
}

/// Called when a job completes (`JobStatus::Done`) so `downloaded_bytes`,
/// `total_bytes`, and `remaining_bytes` reflect the exact finished download.
pub fn finalize_job_bytes(job: &mut Job) {
    fold_active_file_into_completed(job);
    if job.completed_bytes == 0 {
        if let Some(ref resolved) = job.resolved_path {
            let on_disk = disk_file_len(resolved);
            if on_disk > 0 {
                job.completed_bytes = on_disk;
            }
        }
    }
    if job.completed_bytes > 0 {
        job.downloaded_bytes = job.completed_bytes;
    }
    if job.downloaded_bytes > 0 {
        job.total_bytes = Some(job.downloaded_bytes);
        job.downloaded = Some(human_size(job.downloaded_bytes as f64));
    }
    job.remaining_bytes = Some(0);
    job.total_bytes_estimated = false;
}

pub fn recalc_bytes(job: &mut Job) {
    let cur_dl = job.file_downloaded_bytes.unwrap_or(0);
    job.downloaded_bytes = job.completed_bytes.saturating_add(cur_dl);
    if job.downloaded_bytes > 0 {
        job.downloaded = Some(human_size(job.downloaded_bytes as f64));
    }

    if job.mode == DriveKind::File || job.total_files == Some(1) {
        if let Some(ft) = job.file_total_bytes {
            let tot = ft.max(job.downloaded_bytes);
            job.total_bytes = Some(tot);
            job.remaining_bytes = Some(tot.saturating_sub(job.downloaded_bytes));
            job.total_bytes_estimated = false;
        } else if job.completed_bytes > 0 && job.active_path.is_none() {
            job.total_bytes = Some(job.completed_bytes);
            job.remaining_bytes = Some(0);
            job.total_bytes_estimated = false;
        } else {
            job.remaining_bytes = job
                .total_bytes
                .map(|t| t.saturating_sub(job.downloaded_bytes));
        }
        return;
    }

    // Folder mode
    let cur_has_total = job.file_total_bytes.is_some();
    let known_files = job.done_files + u32::from(cur_has_total);
    let known_bytes = job
        .completed_bytes
        .saturating_add(job.file_total_bytes.unwrap_or(0));

    if let Some(total_files) = job.total_files {
        if total_files > 0 && known_files > 0 && known_bytes > 0 {
            if known_files >= total_files {
                let tot = known_bytes.max(job.downloaded_bytes);
                job.total_bytes = Some(tot);
                job.remaining_bytes = Some(tot.saturating_sub(job.downloaded_bytes));
                job.total_bytes_estimated = false;
            } else {
                let avg = (known_bytes as f64) / (known_files as f64);
                let est = ((avg * (total_files as f64)).round() as u64)
                    .max(known_bytes)
                    .max(job.downloaded_bytes);
                job.total_bytes = Some(est);
                job.remaining_bytes = Some(est.saturating_sub(job.downloaded_bytes));
                job.total_bytes_estimated = true;
            }
            return;
        }
    }

    if known_bytes > 0 {
        let tot = known_bytes.max(job.downloaded_bytes);
        job.total_bytes = Some(tot);
        job.remaining_bytes = Some(tot.saturating_sub(job.downloaded_bytes));
        job.total_bytes_estimated = true;
    }
}

pub fn recalc_percent(job: &mut Job) {
    let frac = job.file_percent;
    let done = job.done_files as f64;
    if let Some(total) = job.total_files {
        if total > 0 {
            let sub = frac.unwrap_or(0.0) / 100.0;
            let pct = (done + sub) * 100.0 / (total as f64);
            let clamped = pct.min(99.9);
            job.percent = (clamped * 10.0).round() / 10.0;
            recalc_bytes(job);
            return;
        }
    }
    if let Some(f) = frac {
        let clamped = f.min(99.9);
        job.percent = (clamped * 10.0).round() / 10.0;
    }
    recalc_bytes(job);
}

pub fn handle_line(job: &mut Job, line: &str) {
    let low = line.to_lowercase();
    if low.starts_with("processing file ") {
        let rest = line["processing file ".len()..].trim();
        let mut parts = rest.splitn(2, ' ');
        let first = parts.next().unwrap_or("");
        let name = parts
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(first);
        job.attempt_files += 1;
        if job.active_path.is_none() && !name.is_empty() {
            job.current_file = Some(name.to_string());
        }
        if job.file_percent.is_none() {
            job.file_percent = Some(0.0);
        }
        recalc_percent(job);
        return;
    }

    if let Some(rest) = line.strip_prefix("To: ") {
        let path = rest.trim().to_string();
        if let Some(prev) = job.active_path.clone() {
            if prev != path {
                job.done_files += 1;
                fold_active_file_into_completed(job);
            }
        }
        job.active_path = Some(path.clone());
        if let Some(fname) = Path::new(&path).file_name().and_then(|n| n.to_str()) {
            if !fname.is_empty() {
                job.current_file = Some(fname.to_string());
            }
        }
        job.file_percent = Some(0.0);
        job.file_downloaded_bytes = None;
        job.file_total_bytes = None;
        job.speed = None;
        job.eta = None;
        job.resolved_path = Some(path);
        recalc_percent(job);
        return;
    }

    if low.starts_with("skipping already downloaded file ") {
        let skipped_path = line["skipping already downloaded file ".len()..].trim();
        fold_active_file_into_completed(job);
        let skipped_bytes = disk_file_len(skipped_path);
        job.completed_bytes = job.completed_bytes.saturating_add(skipped_bytes);
        job.done_files += 1;
        job.attempt_files += 1;
        recalc_percent(job);
        return;
    }

    if low.starts_with("retrieving folder contents") {
        job.phase = "listando arquivos".to_string();
        return;
    }

    if low.starts_with("building directory structure") {
        job.phase = "montando estrutura de pastas".to_string();
        return;
    }

    if low.starts_with("download completed") {
        job.phase = "finalizando".to_string();
        return;
    }

    if low.starts_with("error:")
        || low.starts_with("traceback")
        || low.starts_with("gdown.exceptions")
        || low.starts_with("downloaderror")
    {
        if line.len() < 600 {
            job.error_now = Some(line.to_string());
        }
        return;
    }

    if low.starts_with("failed to download ")
        || low.starts_with("failed to retrieve folder contents")
        || low.starts_with("failed to parse folder contents")
        || low.starts_with("failed to retrieve file url")
        || low.starts_with("cannot retrieve the public link")
        || low.starts_with("access denied with the following error")
        || low.starts_with("timed out:")
        || low.starts_with("no google cookies found in ")
    {
        let snippet: String = line.chars().take(400).collect();
        if low.starts_with("cannot retrieve the public link")
            && job
                .error_now
                .as_deref()
                .map(|p| p.to_lowercase().starts_with("failed to retrieve file url"))
                .unwrap_or(false)
        {
            job.error_now = Some(format!("Failed to retrieve file url: {snippet}"));
        } else {
            job.error_now = Some(snippet);
        }
        return;
    }

    // `--cookies-from-browser` could not read the browser profile (usually macOS
    // blocking access to another app's data: Full Disk Access is missing).
    if low.starts_with("failed to import cookies") {
        job.error_now = Some(line.chars().take(400).collect());
        return;
    }
    if low.contains("cookies database") && low.contains("could not find") {
        let detail: String = line.chars().take(300).collect();
        let prev = job.error_now.clone().unwrap_or_default();
        job.error_now = Some(format!("{prev} {detail}").trim().to_string());
        return;
    }

    if low.starts_with("warning:")
        || low.starts_with("using proxy:")
        || low.starts_with("using cookies")
        || low.starts_with("resume:")
        || low.starts_with("from:")
    {
        return;
    }

    if is_tqdm_progress_line(line) {
        if let Some(caps) = tqdm_re().captures(line) {
            let size = caps.name("size").and_then(|m| parse_size(m.as_str()));
            let total = caps.name("total").and_then(|m| parse_size(m.as_str()));
            let pct = if let Some(p) = caps.name("pct") {
                p.as_str().parse::<f64>().ok()
            } else if let (Some(sz), Some(tot)) = (size, total) {
                if tot > 0.0 {
                    Some((sz * 100.0 / tot).min(100.0))
                } else {
                    None
                }
            } else {
                None
            };

            if let Some(p) = pct {
                job.file_percent = Some(p);
            }
            if let Some(sz) = size {
                job.file_downloaded_bytes = Some(sz.max(0.0) as u64);
            }
            if let Some(tot) = total {
                job.file_total_bytes = Some(tot.max(0.0) as u64);
            }

            let speed = caps
                .name("speed")
                .map(|m| m.as_str().trim())
                .unwrap_or("");
            job.speed = if !speed.is_empty() && speed != "?B/s" {
                Some(speed.to_string())
            } else {
                None
            };

            let eta = caps.name("eta").map(|m| m.as_str().trim()).unwrap_or("");
            job.eta = if !eta.is_empty() && eta != "?" && eta != "00:00" {
                Some(eta.to_string())
            } else {
                None
            };

            recalc_percent(job);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DriveKind, JobStatus};

    fn sample_job() -> Job {
        Job {
            id: "test".to_string(),
            url: "https://drive.google.com/drive/folders/123".to_string(),
            private: false,
            name: "Folder".to_string(),
            dest: "/tmp".to_string(),
            mode: DriveKind::Folder,
            status: JobStatus::Running,
            phase: String::new(),
            created_at: 0.0,
            started_at: None,
            finished_at: None,
            attempts: 1,
            tries: 8,
            total_files: Some(4),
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
            log_path: String::new(),
            cookie_file: None,
            cookies_from_browser: None,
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
        }
    }

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_size("500B"), Some(500.0));
        assert_eq!(parse_size("10.0MB"), Some(10_000_000.0));
        assert_eq!(parse_size("1.5G"), Some(1_500_000_000.0));
        assert_eq!(parse_size("bad"), None);
        assert_eq!(human_size(10_000_000.0), "10.0 MB");
    }

    #[test]
    fn parses_gdown_and_tqdm_sequence_with_bytes() {
        let mut job = sample_job();
        handle_line(&mut job, "Retrieving folder contents");
        assert_eq!(job.phase, "listando arquivos");

        handle_line(&mut job, "Processing file id0 foto1.CR2");
        assert_eq!(job.attempt_files, 1);
        assert_eq!(job.current_file.as_deref(), Some("foto1.CR2"));

        handle_line(&mut job, "To: /tmp/Pasta/foto1.CR2");
        assert_eq!(job.resolved_path.as_deref(), Some("/tmp/Pasta/foto1.CR2"));

        handle_line(
            &mut job,
            " 50%|##############              | 5.0MB/10.0MB [00:05<00:05, 12.3MB/s]",
        );
        assert_eq!(job.file_percent, Some(50.0));
        assert_eq!(job.speed.as_deref(), Some("12.3MB/s"));
        assert_eq!(job.eta.as_deref(), Some("00:05"));
        assert_eq!(job.percent, 12.5);
        assert_eq!(job.downloaded_bytes, 5_000_000);
        assert_eq!(job.total_bytes, Some(40_000_000));
        assert_eq!(job.remaining_bytes, Some(35_000_000));
        assert!(job.total_bytes_estimated);

        handle_line(&mut job, "To: /tmp/Pasta/video.mp4");
        assert_eq!(job.done_files, 1);
        assert_eq!(job.completed_bytes, 10_000_000);
        assert_eq!(job.downloaded_bytes, 10_000_000);
        assert_eq!(job.current_file.as_deref(), Some("video.mp4"));
        assert_eq!(job.speed, None);

        handle_line(
            &mut job,
            "Skipping already downloaded file /tmp/Pasta/nonexistent_audio.wav",
        );
        assert_eq!(job.done_files, 2);
        assert_eq!(job.attempt_files, 2);
    }

    #[test]
    fn detects_browser_cookie_import_failure() {
        let mut job = sample_job();
        handle_line(
            &mut job,
            "Failed to import cookies from brave into /tmp/cookies.txt:",
        );
        handle_line(
            &mut job,
            "could not find brave cookies database in \"/Users/x/Library/Application Support/BraveSoftware/Brave-Browser\"",
        );
        let err = job.error_now.unwrap();
        assert!(err.starts_with("Failed to import cookies from brave"));
        assert!(err.contains("could not find brave cookies database"));
    }

    #[test]
    fn single_file_bytes_are_exact() {
        let mut job = sample_job();
        job.mode = DriveKind::File;
        job.total_files = Some(1);

        handle_line(&mut job, "To: /tmp/archive.zip");
        handle_line(
            &mut job,
            " 25%|#######                     | 25.0MB/100.0MB [00:02<00:06, 12.5MB/s]",
        );
        assert_eq!(job.downloaded_bytes, 25_000_000);
        assert_eq!(job.total_bytes, Some(100_000_000));
        assert_eq!(job.remaining_bytes, Some(75_000_000));
        assert!(!job.total_bytes_estimated);

        finalize_job_bytes(&mut job);
        assert_eq!(job.downloaded_bytes, 100_000_000);
        assert_eq!(job.total_bytes, Some(100_000_000));
        assert_eq!(job.remaining_bytes, Some(0));
        assert!(!job.total_bytes_estimated);
    }

    #[test]
    fn parses_real_gdown_tqdm_without_byte_suffix() {
        // O gdown usa tqdm com unit_scale e sem unit: "1.81G/2.80G" (sem o "B").
        let mut job = sample_job();
        handle_line(&mut job, "To: /tmp/Folder/entrevista_01.mov");
        handle_line(
            &mut job,
            " 54%|█████████▍     | 1.81G/2.80G [00:41<01:49, 28.4MB/s]",
        );
        assert_eq!(job.file_percent, Some(54.0));
        assert_eq!(job.speed.as_deref(), Some("28.4MB/s"));
        assert_eq!(job.eta.as_deref(), Some("01:49"));
        assert_eq!(job.file_downloaded_bytes, Some(1_810_000_000));
        assert_eq!(job.file_total_bytes, Some(2_800_000_000));
    }

    #[test]
    fn parses_kilo_sizes_and_si_prefixes_without_byte_suffix() {
        let mut job = sample_job();
        handle_line(&mut job, "To: /tmp/Folder/video.mp4");
        handle_line(
            &mut job,
            "  0%|          | 524k/3.42G [00:00<24:10, 2.36MB/s]",
        );
        assert_eq!(job.file_percent, Some(0.0));
        assert_eq!(job.file_downloaded_bytes, Some(524_000));
        assert_eq!(job.file_total_bytes, Some(3_420_000_000));
        assert_eq!(job.speed.as_deref(), Some("2.36MB/s"));
    }

    #[test]
    fn captures_folder_retrieval_403_and_file_url_errors() {
        let mut job = sample_job();
        handle_line(
            &mut job,
            "Failed to retrieve folder contents for folder ID: 1SkXkoOw6b85X2oIDj_YupASAWKHbZqrV (status code 403). You may need to change the permission to 'Anyone with the link', or have had many accesses.",
        );
        let err = job.error_now.as_deref().unwrap_or("");
        assert!(err.contains("Failed to retrieve folder contents"), "got: {err}");
        assert!(err.contains("status code 403"), "got: {err}");

        let mut job2 = sample_job();
        handle_line(&mut job2, "Cannot retrieve the public link of the file.");
        assert!(job2
            .error_now
            .as_deref()
            .unwrap_or("")
            .contains("Cannot retrieve the public link"));
    }
}
