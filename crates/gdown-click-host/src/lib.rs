use serde_json::{json, Value};
use std::fs;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const HOST_NAME: &str = "com.lulamov.gdownhost";
pub const DEFAULT_PORT: u16 = 8765;
pub const BUNDLE_ID: &str = "com.lulamov.gdown-click";
const MAX_MSG_BYTES: usize = 16 * 1024 * 1024;

pub fn read_message<R: Read>(reader: &mut R) -> Option<Value> {
    let mut len_buf = [0u8; 4];
    if reader.read_exact(&mut len_buf).is_err() {
        return None;
    }
    let size = u32::from_le_bytes(len_buf) as usize;
    if size == 0 || size > MAX_MSG_BYTES {
        return None;
    }
    let mut data = vec![0u8; size];
    if reader.read_exact(&mut data).is_err() {
        return None;
    }
    serde_json::from_slice(&data).ok()
}

pub fn write_message<W: Write>(writer: &mut W, obj: &Value) -> io::Result<()> {
    let data = serde_json::to_vec(obj)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let len = (data.len() as u32).to_le_bytes();
    writer.write_all(&len)?;
    writer.write_all(&data)?;
    writer.flush()
}

fn config_path() -> PathBuf {
    let base = match std::env::var("GDOWN_CLICK_HOME") {
        Ok(val) if !val.trim().is_empty() => PathBuf::from(val.trim()),
        _ => dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".config")
            .join("gdown-click"),
    };
    base.join("config.json")
}

pub fn load_port() -> u16 {
    let path = config_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return DEFAULT_PORT;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return DEFAULT_PORT;
    };
    val.get("port")
        .and_then(|p| p.as_u64())
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p > 0)
        .unwrap_or(DEFAULT_PORT)
}

fn app_url(port: u16, path: &str) -> String {
    format!("http://127.0.0.1:{port}{path}")
}

pub fn ping(port: u16) -> bool {
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(1200))
        .build()
    else {
        return false;
    };
    let Ok(resp) = client.get(app_url(port, "/api/ping")).send() else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Ok(data) = resp.json::<Value>() else {
        return false;
    };
    data.get("app").and_then(|v| v.as_str()) == Some("gdown-click")
}

pub fn port_open(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok()
}

pub fn launch_app() -> bool {
    if std::env::var("GDOWN_CLICK_NO_LAUNCH").ok().as_deref() == Some("1") {
        return false;
    }

    #[cfg(target_os = "macos")]
    {
        let mut candidates = Vec::new();
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join("Applications").join("gdown-click.app"));
        }
        candidates.push(PathBuf::from("/Applications/gdown-click.app"));

        for bundle in candidates {
            if bundle.is_dir() {
                let ok = Command::new("open")
                    .arg("-a")
                    .arg(&bundle)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if ok {
                    return true;
                }
            }
        }

        Command::new("open")
            .args(["-b", BUNDLE_ID])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let app = dir.join("gdown-click.exe");
                if app.is_file() {
                    return Command::new(app)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .is_ok();
                }
            }
        }
        false
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let app = dir.join("gdown-click");
                if app.is_file() {
                    return Command::new(app)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .is_ok();
                }
            }
        }
        Command::new("gdown-click")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    }
}

fn wait_app(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if ping(port) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

enum PostError {
    Http(u16, String),
    Transport(String),
}

fn post_json(port: u16, path: &str, payload: &Value) -> Result<Value, PostError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| PostError::Transport(e.to_string()))?;

    let resp = client
        .post(app_url(port, path))
        .json(payload)
        .send()
        .map_err(|e| PostError::Transport(e.to_string()))?;

    let status = resp.status();
    if !status.is_success() {
        let detail: String = resp
            .text()
            .unwrap_or_default()
            .chars()
            .take(300)
            .collect();
        return Err(PostError::Http(status.as_u16(), detail));
    }

    resp.json::<Value>()
        .map_err(|e| PostError::Transport(e.to_string()))
}

fn is_pt(msg: &Option<Value>) -> bool {
    msg.as_ref()
        .and_then(|v| v.get("lang"))
        .and_then(|v| v.as_str())
        == Some("pt")
}

fn t<'a>(pt: bool, en: &'a str, pt_br: &'a str) -> &'a str {
    if pt {
        pt_br
    } else {
        en
    }
}

pub fn handle_message(msg: Option<Value>) -> Value {
    let pt = is_pt(&msg);
    let Some(obj) = msg else {
        return json!({
            "ok": false,
            "error": t(pt, "invalid message", "mensagem inválida"),
        });
    };

    let Some(raw_url) = obj.get("url").and_then(|v| v.as_str()) else {
        return json!({
            "ok": false,
            "error": t(pt, "invalid message", "mensagem inválida"),
        });
    };

    let port = load_port();
    let url = raw_url.trim().to_string();
    let title = obj
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| Value::String(s.to_string()))
        .unwrap_or(Value::Null);
    let cookies = obj
        .get("cookies")
        .filter(|v| v.is_array())
        .cloned()
        .unwrap_or_else(|| json!([]));
    let cookies_count = cookies.as_array().map(|a| a.len()).unwrap_or(0);

    let payload = json!({
        "url": url,
        "title": title,
        "cookies": cookies,
        "source": "extension",
    });

    if !ping(port) {
        if port_open(port) {
            return json!({
                "ok": false,
                "error": if pt {
                    format!("a porta {port} está ocupada por outro programa")
                } else {
                    format!("port {port} is in use by another program")
                },
            });
        }
        if !launch_app() {
            return json!({
                "ok": false,
                "error": t(
                    pt,
                    "could not find gdown-click.app — run ./install.sh",
                    "não achei o gdown-click.app — rode ./install.sh",
                ),
            });
        }
        if !wait_app(port, Duration::from_secs(25)) {
            return json!({
                "ok": false,
                "error": t(
                    pt,
                    "could not start the gdown-click app",
                    "não consegui iniciar o app gdown-click",
                ),
            });
        }
    }

    match post_json(port, "/api/request", &payload) {
        Ok(res) => {
            let ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            json!({
                "ok": ok,
                "mode": "recebido",
                "cookies": cookies_count,
                "port": port,
            })
        }
        Err(PostError::Http(code, detail)) => json!({
            "ok": false,
            "error": if pt {
                format!("app respondeu {code} {detail}")
            } else {
                format!("app responded {code} {detail}")
            },
        }),
        Err(PostError::Transport(err)) => json!({
            "ok": false,
            "error": if pt {
                format!("falha ao falar com o app: {err}")
            } else {
                format!("failed to talk to the app: {err}")
            },
        }),
    }
}

pub fn run_stdio() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();

    let msg = read_message(&mut reader);
    let reply = handle_message(msg);
    write_message(&mut writer, &reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn framing_roundtrip() {
        let input = json!({"url": "https://drive.google.com/drive/folders/abc", "lang": "pt"});
        let mut buf = Vec::new();
        write_message(&mut buf, &input).unwrap();

        let mut cursor = Cursor::new(buf);
        let parsed = read_message(&mut cursor).unwrap();
        assert_eq!(parsed, input);
    }

    #[test]
    fn read_message_handles_eof_and_invalid_json() {
        let mut empty = Cursor::new(Vec::<u8>::new());
        assert!(read_message(&mut empty).is_none());

        let mut bad = Vec::new();
        bad.extend_from_slice(&(3u32).to_le_bytes());
        bad.extend_from_slice(b"{{{");
        let mut cursor = Cursor::new(bad);
        assert!(read_message(&mut cursor).is_none());

        let mut zero = Cursor::new((0u32).to_le_bytes().to_vec());
        assert!(read_message(&mut zero).is_none());
    }
}
