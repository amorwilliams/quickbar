//! Local loopback HTTP API for the tray daemon.
use crate::core::daemon::Daemon;
use crate::core::runtime::{generate_token, write_runtime, RuntimeInfo};
use serde::Deserialize;
use serde_json::json;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

pub struct ApiServer {
    pub info: RuntimeInfo,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl ApiServer {
    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = ureq::get(&format!("{}/health", self.info.base_url()))
            .timeout(std::time::Duration::from_millis(200))
            .call();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

pub fn start(daemon: Arc<Daemon>) -> Result<ApiServer, String> {
    let server = Server::http("127.0.0.1:0").map_err(|e| format!("bind API: {e}"))?;
    let port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .ok_or_else(|| "API bound address missing port".to_string())?;

    let info = RuntimeInfo {
        pid: std::process::id(),
        port,
        host: "127.0.0.1".into(),
        token: generate_token(),
        started_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };
    write_runtime(&info)?;

    let stop = Arc::new(AtomicBool::new(false));
    let stop_t = stop.clone();
    let token = info.token.clone();
    let handle = std::thread::Builder::new()
        .name("quickbar-api".into())
        .spawn(move || serve_loop(server, daemon, token, stop_t))
        .map_err(|e| format!("spawn API thread: {e}"))?;

    Ok(ApiServer {
        info,
        stop,
        handle: Some(handle),
    })
}

fn serve_loop(server: Server, daemon: Arc<Daemon>, token: String, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        let request = match server.recv_timeout(std::time::Duration::from_millis(500)) {
            Ok(Some(r)) => r,
            Ok(None) => continue,
            Err(_) => continue,
        };
        if stop.load(Ordering::SeqCst) {
            let _ = request.respond(Response::empty(200));
            break;
        }
        // One thread per request so long Splash starts do not block /health.
        let daemon = daemon.clone();
        let token = token.clone();
        let _ = std::thread::Builder::new()
            .name("quickbar-api-req".into())
            .spawn(move || handle_request(request, &daemon, &token));
    }
}

fn handle_request(mut request: Request, daemon: &Daemon, token: &str) {
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    let method = request.method().clone();

    if path == "/health" {
        return respond_json(request, 200, &json!({ "ok": true, "service": "quickbar" }));
    }

    if !authorized(&request, token) {
        return respond_json(
            request,
            401,
            &json!({ "ok": false, "error": "unauthorized" }),
        );
    }

    match dispatch(daemon, &method, &path, &mut request) {
        Ok((code, body)) => respond_raw(request, code, body),
        Err((code, msg)) => respond_json(request, code, &json!({ "ok": false, "error": msg })),
    }
}

fn authorized(request: &Request, token: &str) -> bool {
    for h in request.headers() {
        let name = h.field.as_str().to_string();
        let value = h.value.as_str().to_string();
        if name.eq_ignore_ascii_case("x-quickbar-token") && value == token {
            return true;
        }
        if name.eq_ignore_ascii_case("authorization") {
            if let Some(rest) = value.strip_prefix("Bearer ") {
                if rest == token {
                    return true;
                }
            }
        }
    }
    false
}

fn dispatch(
    daemon: &Daemon,
    method: &Method,
    path: &str,
    request: &mut Request,
) -> Result<(u16, String), (u16, String)> {
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (method, parts.as_slice()) {
        (Method::Get, ["v1", "tools"]) => ser(daemon.list_tools()),
        (Method::Get, ["v1", "status"]) => ser(daemon.tool_status(None).map_err(bad)?),
        (Method::Get, ["v1", "status", id]) => ser(daemon.tool_status(Some(id)).map_err(bad)?),
        (Method::Get, ["v1", "models"]) => ser(daemon.list_models("splash").map_err(bad)?),
        (Method::Get, ["v1", "models", id]) => ser(daemon.list_models(id).map_err(bad)?),
        (Method::Post, ["v1", "run"]) => {
            #[derive(Deserialize)]
            struct Body {
                tool: String,
                action: String,
                model: Option<String>,
            }
            let body: Body = read_json(request)?;
            ser(daemon
                .run(&body.tool, &body.action, body.model.as_deref())
                .map_err(bad)?)
        }
        (Method::Post, ["v1", "pin", id]) => ser(daemon.pin(id).map_err(bad)?),
        (Method::Post, ["v1", "unpin", id]) => ser(daemon.unpin(id).map_err(bad)?),
        (Method::Post, ["v1", "move", id]) => {
            #[derive(Deserialize)]
            struct Body {
                direction: String,
            }
            let body: Body = read_json(request)?;
            ser(daemon.move_pin(id, &body.direction).map_err(bad)?)
        }
        (Method::Get, ["v1", "stats"]) => ser(daemon.stats()),
        (Method::Post, ["v1", "stats", "clear"]) => {
            daemon.clear_stats().map_err(bad)?;
            ser(json!({ "ok": true }))
        }
        (Method::Get, ["v1", "prefs"]) => ser(daemon.prefs_info()),
        (Method::Get, ["v1", "autostart"]) => ser(daemon.get_autostart().map_err(bad)?),
        (Method::Post, ["v1", "autostart"]) => {
            #[derive(Deserialize)]
            struct Body {
                enabled: bool,
            }
            let body: Body = read_json(request)?;
            ser(daemon.set_autostart(body.enabled).map_err(bad)?)
        }
        (Method::Post, ["v1", "reload"]) => ser(daemon.reload().map_err(bad)?),
        _ => Err((404, format!("no route {method:?} {path}"))),
    }
}

fn bad(e: String) -> (u16, String) {
    let code = if e.contains("not found") { 404 } else { 400 };
    (code, e)
}

fn ser<T: serde::Serialize>(v: T) -> Result<(u16, String), (u16, String)> {
    serde_json::to_string(&v)
        .map(|s| (200, s))
        .map_err(|e| (500, e.to_string()))
}

fn read_json<T: for<'de> Deserialize<'de>>(request: &mut Request) -> Result<T, (u16, String)> {
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut request.as_reader(), &mut buf)
        .map_err(|e| (400, format!("read body: {e}")))?;
    if buf.is_empty() {
        return Err((400, "expected JSON body".into()));
    }
    serde_json::from_slice(&buf).map_err(|e| (400, format!("invalid JSON: {e}")))
}

fn respond_json(request: Request, code: u16, value: &serde_json::Value) {
    respond_raw(request, code, value.to_string());
}

fn respond_raw(request: Request, code: u16, body: String) {
    let len = body.len();
    let response = Response::new(
        StatusCode(code),
        vec![
            Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..])
                .unwrap(),
            Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap(),
        ],
        Cursor::new(body.into_bytes()),
        Some(len),
        None,
    );
    let _ = request.respond(response);
}
