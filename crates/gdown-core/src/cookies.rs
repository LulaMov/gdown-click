use crate::config::atomic_write;
use crate::models::CookieInput;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Write browser cookies in Netscape HTTP Cookie File format (expected by gdown).
/// Sets file permissions to `0600` on Unix.
pub fn write_cookie_file(
    cookie_dir: &Path,
    job_id: &str,
    cookies: &[CookieInput],
) -> std::io::Result<PathBuf> {
    let path = cookie_dir.join(format!("{job_id}.txt"));
    let mut lines = vec![
        "# Netscape HTTP Cookie File".to_string(),
        "# gerado por gdown-click".to_string(),
        String::new(),
    ];
    let mut seen: HashSet<(String, String, String)> = HashSet::new();

    for c in cookies {
        let domain = c.domain.trim();
        let name = c.name.trim();
        if domain.is_empty() || name.is_empty() {
            continue;
        }
        let cookie_path = if c.path.is_empty() {
            "/".to_string()
        } else {
            c.path.replace('\t', "")
        };
        let key = (domain.to_string(), cookie_path.clone(), name.to_string());
        if !seen.insert(key) {
            continue;
        }
        let value = c.value.replace(['\t', '\n', '\r'], "");
        let include = if domain.starts_with('.') {
            "TRUE"
        } else {
            "FALSE"
        };
        let secure = if c.secure { "TRUE" } else { "FALSE" };
        let expires = c
            .expiration_date
            .map(|e| if e.is_finite() && e >= 0.0 { e as i64 } else { 0 })
            .unwrap_or(0);

        lines.push(format!(
            "{domain}\t{include}\t{cookie_path}\t{secure}\t{expires}\t{name}\t{value}"
        ));
    }

    let content = format!("{}\n", lines.join("\n"));
    atomic_write(&path, &content, Some(0o600))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn writes_netscape_cookies_and_dedups() {
        let tmp = TempDir::new().unwrap();
        let cookies = vec![
            CookieInput {
                name: "SID".to_string(),
                value: "val\t1\n".to_string(),
                domain: ".google.com".to_string(),
                path: "/".to_string(),
                secure: true,
                http_only: true,
                session: false,
                expiration_date: Some(1800000000.9),
            },
            CookieInput {
                name: "SID".to_string(),
                value: "duplicate".to_string(),
                domain: ".google.com".to_string(),
                path: "/".to_string(),
                secure: true,
                http_only: true,
                session: false,
                expiration_date: None,
            },
            CookieInput {
                name: "".to_string(),
                value: "ignored".to_string(),
                domain: ".google.com".to_string(),
                path: "/".to_string(),
                secure: false,
                http_only: false,
                session: true,
                expiration_date: None,
            },
        ];

        let out = write_cookie_file(tmp.path(), "job123", &cookies).unwrap();
        let body = fs::read_to_string(&out).unwrap();
        assert!(body.contains(".google.com\tTRUE\t/\tTRUE\t1800000000\tSID\tval1"));
        assert!(!body.contains("duplicate"));
        assert!(!body.contains("ignored"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&out).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }
}
