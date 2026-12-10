use axum::{
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use gdown_core::{CookieInput, JobManager, PendingRequestPublic, APP_NAME, APP_VERSION};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use tokio::net::TcpListener;

pub type RequestCallback = Arc<dyn Fn(PendingRequestPublic, bool) + Send + Sync>;

#[derive(Clone)]
pub struct BridgeState {
    pub mgr: Arc<JobManager>,
    pub on_request: RequestCallback,
}

#[derive(Debug, Deserialize)]
pub struct IncomingRequest {
    pub url: String,
    pub title: Option<String>,
    pub cookies: Option<Vec<CookieInput>>,
    pub dest: Option<String>,
    #[allow(dead_code)]
    pub source: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IncomingNotice {
    pub text: String,
    pub error: Option<bool>,
}

pub fn build_router(mgr: Arc<JobManager>, on_request: RequestCallback) -> Router {
    let state = BridgeState { mgr, on_request };
    Router::new()
        .route("/api/ping", get(handle_ping))
        .route("/api/request", post(handle_request))
        .route("/api/notice", post(handle_notice))
        .with_state(state)
}

pub async fn serve(port: u16, router: Router) {
    let addr = format!("127.0.0.1:{port}");
    match TcpListener::bind(&addr).await {
        Ok(listener) => {
            if let Err(err) = axum::serve(listener, router).await {
                eprintln!("[gdown-click] bridge server error on {addr}: {err}");
            }
        }
        Err(err) => {
            eprintln!("[gdown-click] failed to bind local bridge on {addr}: {err}");
        }
    }
}

async fn handle_ping() -> impl IntoResponse {
    Json(json!({
        "app": APP_NAME,
        "version": APP_VERSION,
        "ui": "tauri",
        "pid": std::process::id(),
    }))
}

async fn handle_request(
    State(state): State<BridgeState>,
    Json(body): Json<IncomingRequest>,
) -> impl IntoResponse {
    let cookies = body.cookies.unwrap_or_default();
    let cookie_count = cookies.len();
    match state
        .mgr
        .add_pending(&body.url, body.title, cookies, body.dest)
    {
        Ok(req) => {
            let focus = state.mgr.snapshot().config.focus_on_request;
            let public_req = PendingRequestPublic {
                id: req.id.clone(),
                url: req.url.clone(),
                title: req.title.clone(),
                kind: req.kind,
                created_at: req.created_at,
                dest: req.dest.clone(),
                cookie_count,
            };
            (state.on_request)(public_req, focus);
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "request": {
                        "id": req.id,
                        "url": req.url,
                    }
                })),
            )
        }
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": err.to_string() })),
        ),
    }
}

async fn handle_notice(
    State(state): State<BridgeState>,
    Json(body): Json<IncomingNotice>,
) -> impl IntoResponse {
    if state
        .mgr
        .add_notice(&body.text, body.error.unwrap_or(false))
        .is_some()
    {
        (StatusCode::OK, Json(json!({ "ok": true })))
    } else {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "empty text" })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdown_core::AppPaths;
    use serde_json::Value;
    use std::sync::Mutex;
    use tempfile::TempDir;

    async fn spawn_test_bridge() -> (
        u16,
        Arc<JobManager>,
        Arc<Mutex<Vec<(PendingRequestPublic, bool)>>>,
        TempDir,
    ) {
        let tmp = TempDir::new().unwrap();
        let paths = AppPaths::from_dir(tmp.path().to_path_buf());
        let mgr = JobManager::new(paths, None);
        let received = Arc::new(Mutex::new(Vec::new()));
        let rec_clone = Arc::clone(&received);
        let cb: RequestCallback = Arc::new(move |req, focus| {
            rec_clone.lock().unwrap().push((req, focus));
        });
        let router = build_router(Arc::clone(&mgr), cb);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        (port, mgr, received, tmp)
    }

    #[tokio::test]
    async fn bridge_ping_request_and_notice() {
        let (port, mgr, received, _tmp) = spawn_test_bridge().await;
        let client = reqwest::Client::new();
        let base = format!("http://127.0.0.1:{port}");

        // 1. GET /api/ping
        let ping_res: Value = client
            .get(format!("{base}/api/ping"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(ping_res["app"], "gdown-click");
        assert_eq!(ping_res["ui"], "tauri");

        // 2. POST /api/request
        let req_res = client
            .post(format!("{base}/api/request"))
            .json(&json!({
                "url": "https://drive.google.com/drive/folders/BRIDGE1234567890",
                "title": "Bridge Folder",
                "cookies": [
                    {
                        "name": "SID",
                        "value": "abc",
                        "domain": ".google.com",
                        "path": "/",
                        "secure": true,
                        "httpOnly": true,
                        "session": false
                    }
                ],
                "source": "extension"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(req_res.status(), 200);
        let req_json: Value = req_res.json().await.unwrap();
        assert_eq!(req_json["ok"], true);

        let snap = mgr.snapshot();
        assert_eq!(snap.pending.len(), 1);
        assert_eq!(snap.pending[0].title.as_deref(), Some("Bridge Folder"));
        assert_eq!(snap.pending[0].cookie_count, 1);

        {
            let cb_items = received.lock().unwrap();
            assert_eq!(cb_items.len(), 1);
            assert_eq!(cb_items[0].0.title.as_deref(), Some("Bridge Folder"));
            assert!(cb_items[0].1);
        }

        // 3. POST /api/notice
        let notice_res = client
            .post(format!("{base}/api/notice"))
            .json(&json!({ "text": "Download externo finalizado", "error": false }))
            .send()
            .await
            .unwrap();
        assert_eq!(notice_res.status(), 200);
        let snap2 = mgr.snapshot();
        assert_eq!(snap2.notices.len(), 1);
        assert_eq!(snap2.notices[0].text, "Download externo finalizado");

        mgr.shutdown();
    }
}
