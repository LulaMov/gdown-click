use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use tempfile::TempDir;

fn frame(val: &Value) -> Vec<u8> {
    let data = serde_json::to_vec(val).unwrap();
    let mut out = Vec::with_capacity(4 + data.len());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

fn unframe(bytes: &[u8]) -> Value {
    assert!(bytes.len() >= 4, "stdout too short: {} bytes", bytes.len());
    let len = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 4 + len, "unexpected trailing/missing bytes");
    serde_json::from_slice(&bytes[4..]).unwrap()
}

fn run_host_bin(home: &std::path::Path, msg: &Value) -> Value {
    let bin = env!("CARGO_BIN_EXE_gdown-click-host");
    let mut child = Command::new(bin)
        .env("GDOWN_CLICK_HOME", home)
        .env("GDOWN_CLICK_NO_LAUNCH", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(&frame(msg)).unwrap();
        stdin.flush().unwrap();
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "host exited with {:?}, stderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    unframe(&output.stdout)
}

fn spawn_mock_http<F>(handler: F) -> (u16, Arc<Mutex<Vec<(String, Value)>>>, thread::JoinHandle<()>)
where
    F: Fn(&str, &Value) -> (u16, Value) + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let recorded_clone = Arc::clone(&recorded);
    let handler = Arc::new(handler);

    let handle = thread::spawn(move || {
        // Handle up to 4 sequential connections (ping + request, etc.)
        for _ in 0..4 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
                continue;
            }
            let mut parts = request_line.split_whitespace();
            let method = parts.next().unwrap_or("");
            let path = parts.next().unwrap_or("").to_string();

            let mut content_len = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    break;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    if k.eq_ignore_ascii_case("content-length") {
                        content_len = v.trim().parse().unwrap_or(0);
                    }
                }
            }

            let mut body_val = Value::Null;
            if content_len > 0 {
                let mut body = vec![0u8; content_len];
                reader.read_exact(&mut body).unwrap();
                body_val = serde_json::from_slice(&body).unwrap_or(Value::Null);
            }

            recorded_clone
                .lock()
                .unwrap()
                .push((format!("{method} {path}"), body_val.clone()));

            let (status, resp_json) = handler(&format!("{method} {path}"), &body_val);
            let resp_bytes = serde_json::to_vec(&resp_json).unwrap();
            let reason = if status == 200 { "OK" } else { "ERROR" };
            let header = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                resp_bytes.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&resp_bytes);
            let _ = stream.flush();

            if path == "/api/request" {
                break;
            }
        }
    });

    (port, recorded, handle)
}

#[test]
fn test_happy_path_delivers_request_and_cookies() {
    let tmp = TempDir::new().unwrap();
    let (port, recorded, handle) = spawn_mock_http(|route, _body| match route {
        "GET /api/ping" => (200, json!({"app": "gdown-click", "version": "3.0.0"})),
        "POST /api/request" => (200, json!({"ok": true})),
        _ => (404, json!({"error": "not found"})),
    });

    fs::write(
        tmp.path().join("config.json"),
        json!({"port": port}).to_string(),
    )
    .unwrap();

    let cookie = json!({
        "name": "SID",
        "value": "secret",
        "domain": ".google.com",
        "path": "/",
        "secure": true,
        "httpOnly": true,
        "session": false,
        "expirationDate": 1800000000.0
    });
    let msg = json!({
        "url": "  https://drive.google.com/drive/folders/ABC123 ",
        "title": "Projeto",
        "cookies": [cookie],
        "lang": "en"
    });

    let reply = run_host_bin(tmp.path(), &msg);
    handle.join().unwrap();

    assert_eq!(
        reply,
        json!({
            "ok": true,
            "mode": "recebido",
            "cookies": 1,
            "port": port
        })
    );

    let reqs = recorded.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[0].0, "GET /api/ping");
    assert_eq!(reqs[1].0, "POST /api/request");
    assert_eq!(
        reqs[1].1,
        json!({
            "url": "https://drive.google.com/drive/folders/ABC123",
            "title": "Projeto",
            "cookies": [cookie],
            "source": "extension"
        })
    );
}

#[test]
fn test_invalid_message_localized_pt() {
    let tmp = TempDir::new().unwrap();
    let reply = run_host_bin(tmp.path(), &json!({"lang": "pt"}));
    assert_eq!(
        reply,
        json!({
            "ok": false,
            "error": "mensagem inválida"
        })
    );
}

#[test]
fn test_port_occupied_by_other_program() {
    let tmp = TempDir::new().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    // Accept up to 2 connections (ping + port_open check) and return non-gdown-click response
    let handle = thread::spawn(move || {
        for _ in 0..2 {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
                );
                let _ = stream.flush();
            }
        }
    });

    fs::write(
        tmp.path().join("config.json"),
        json!({"port": port}).to_string(),
    )
    .unwrap();

    let reply = run_host_bin(
        tmp.path(),
        &json!({
            "url": "https://drive.google.com/drive/folders/XYZ",
            "lang": "en"
        }),
    );
    handle.join().unwrap();

    assert_eq!(
        reply,
        json!({
            "ok": false,
            "error": format!("port {port} is in use by another program")
        })
    );
}
