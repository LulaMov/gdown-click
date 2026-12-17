use crate::models::DriveKind;
use regex::Regex;
use std::sync::OnceLock;
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 \
                  (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

fn multi_user_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)((?:drive|docs)\.google\.com(?:/[^/?#]+)?)/u/(\d+)/").unwrap()
    })
}

fn bare_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[-_A-Za-z0-9]{20,}$").unwrap())
}

fn title_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)<title>(.*?)</title>").unwrap())
}

fn ws_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
}

fn drive_suffix_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\s*-\s*Google Drive\s*$").unwrap())
}

/// Strip `/u/<n>/` from multi-user browser Drive links while preserving `authuser=<n>`.
/// gdown only recognizes folders at `/drive/folders/<id>`; `/drive/u/5/folders/<id>`
/// falls back to the file path and downloads folder HTML, while dropping `5` loses
/// which signed-in Google account has access to private folders/files.
pub fn normalize_drive_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Some(caps) = multi_user_re().captures(trimmed) else {
        return trimmed.to_string();
    };
    let authuser = caps.get(2).map(|m| m.as_str()).unwrap_or("");
    let stripped = multi_user_re().replace(trimmed, "$1/").into_owned();
    if authuser.is_empty() {
        return stripped;
    }

    let (before_frag, frag) = match stripped.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (stripped.as_str(), None),
    };
    let has_authuser = before_frag
        .split_once('?')
        .map(|(_, q)| {
            q.split('&').any(|kv| {
                let k = kv.split('=').next().unwrap_or("");
                k.eq_ignore_ascii_case("authuser")
            })
        })
        .unwrap_or(false);

    let mut out = before_frag.to_string();
    if !has_authuser {
        if out.contains('?') {
            if !out.ends_with('?') && !out.ends_with('&') {
                out.push('&');
            }
        } else {
            out.push('?');
        }
        out.push_str("authuser=");
        out.push_str(authuser);
    }
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
}

pub fn drive_kind(url: &str) -> Option<DriveKind> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let u = if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        trimmed.to_string()
    };
    let low = u.to_lowercase();
    if low.contains("drive.google.com") || low.contains("docs.google.com") {
        if low.contains("/folders/") {
            return Some(DriveKind::Folder);
        }
        if low.contains("/file/d/") || low.contains("uc?id=") || low.contains("open?id=") {
            return Some(DriveKind::File);
        }
        return Some(DriveKind::File);
    }
    if bare_id_re().is_match(&u) {
        return Some(DriveKind::File);
    }
    None
}

pub async fn fetch_title(url: &str) -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(UA)
        .build()
        .ok()?;
    let resp = client.get(url).send().await.ok()?;
    let text = resp.text().await.ok()?;
    let slice: String = text.chars().take(300_000).collect();
    let caps = title_re().captures(&slice)?;
    let raw = caps.get(1)?.as_str();
    let collapsed = ws_re().replace_all(raw, " ");
    let cleaned = drive_suffix_re().replace(collapsed.trim(), "");
    let title = cleaned.trim().to_string();
    let low = title.to_lowercase();
    if title.is_empty() || low == "google drive" || low == "google drive - sign in" {
        return None;
    }
    Some(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_multi_user_urls() {
        assert_eq!(
            normalize_drive_url("  https://drive.google.com/drive/u/5/folders/abc123?usp=sharing "),
            "https://drive.google.com/drive/folders/abc123?usp=sharing&authuser=5"
        );
        assert_eq!(
            normalize_drive_url("https://drive.google.com/drive/u/5/folders/abc123"),
            "https://drive.google.com/drive/folders/abc123?authuser=5"
        );
        assert_eq!(
            normalize_drive_url("https://drive.google.com/file/u/3/d/abc123/view#frag"),
            "https://drive.google.com/file/d/abc123/view?authuser=3#frag"
        );
        assert_eq!(
            normalize_drive_url("https://docs.google.com/document/u/2/d/abc123/edit"),
            "https://docs.google.com/document/d/abc123/edit?authuser=2"
        );
        assert_eq!(
            normalize_drive_url("https://drive.google.com/drive/u/5/folders/abc123?authuser=5"),
            "https://drive.google.com/drive/folders/abc123?authuser=5"
        );
        assert_eq!(
            normalize_drive_url("https://drive.google.com/drive/folders/abc123"),
            "https://drive.google.com/drive/folders/abc123"
        );
    }

    #[test]
    fn detects_drive_kind() {
        assert_eq!(
            drive_kind("https://drive.google.com/drive/folders/1AbCdEfGhIjKlMnOpQrSt"),
            Some(DriveKind::Folder)
        );
        assert_eq!(
            drive_kind("https://drive.google.com/file/d/1AbCdEfGhIjKlMnOpQrSt/view"),
            Some(DriveKind::File)
        );
        assert_eq!(
            drive_kind("https://docs.google.com/document/d/1AbCdEf/edit"),
            Some(DriveKind::File)
        );
        assert_eq!(
            drive_kind("1AbCdEfGhIjKlMnOpQrStUvWxYz"),
            Some(DriveKind::File)
        );
        assert_eq!(drive_kind("https://example.com/foo"), None);
        assert_eq!(drive_kind("not-a-link"), None);
    }
}
