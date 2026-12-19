//! Unix domain socket IPC for the tray/headless daemon (newline-delimited JSON).
//!
//! Protocol v2 (backward compatible with v1):
//! - optional request `id` echoed on responses
//! - `subscribe` upgrades a connection to an event stream
//! - line size / connection / peer-uid limits
use crate::core::daemon::Daemon;
use crate::core::paths::{resolve_data_dir, socket_path};
use crate::core::runtime::{clear_socket_file, write_runtime, RuntimeInfo};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_REQUEST_LINE: usize = 1024 * 1024; // 1 MiB
const MAX_CONNECTIONS: usize = 64;
const READ_TIMEOUT: Duration = Duration::from_secs(300);
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

pub struct IpcServer {
    pub info: RuntimeInfo,
    socket: PathBuf,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl IpcServer {
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = UnixStream::connect(&self.socket);
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake accept() while the path still exists; unlink only after join.
        let _ = UnixStream::connect(&self.socket);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        if self.info.pid == std::process::id() {
            clear_socket_file(&self.socket);
        }
    }
}

pub fn start(daemon: Arc<Daemon>) -> Result<IpcServer, String> {
    let dir = resolve_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("create data dir {}: {e}", dir.display()))?;

    let sock = socket_path();
    // Stale socket from a crashed process blocks bind.
    if sock.exists() {
        let _ = std::fs::remove_file(&sock);
    }

    let listener = UnixListener::bind(&sock).map_err(|e| format!("bind {}: {e}", sock.display()))?;
    let _ = std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600));

    let info = RuntimeInfo {
        pid: std::process::id(),
        socket: sock.to_string_lossy().into_owned(),
        started_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
    };
    write_runtime(&info)?;

    let stop = Arc::new(AtomicBool::new(false));
    let stop_t = stop.clone();
    let sock_t = sock.clone();
    let active = Arc::new(AtomicUsize::new(0));
    let handle = std::thread::Builder::new()
        .name("quickbar-ipc".into())
        .spawn(move || accept_loop(listener, daemon, stop_t, sock_t, active))
        .map_err(|e| format!("spawn IPC thread: {e}"))?;

    Ok(IpcServer {
        info,
        socket: sock,
        stop,
        handle: Some(handle),
    })
}

fn accept_loop(
    listener: UnixListener,
    daemon: Arc<Daemon>,
    stop: Arc<AtomicBool>,
    _sock: PathBuf,
    active: Arc<AtomicUsize>,
) {
    let _ = listener.set_nonblocking(false);
    while !stop.load(Ordering::SeqCst) && !daemon.is_shutdown_requested() {
        match listener.accept() {
            Ok((stream, _)) => {
                if stop.load(Ordering::SeqCst) || daemon.is_shutdown_requested() {
                    break;
                }
                if !peer_uid_ok(&stream) {
                    let _ = write_response(
                        &stream,
                        &json!({
                            "ok": false,
                            "error": "peer uid mismatch",
                            "code": "permission_denied"
                        }),
                    );
                    continue;
                }
                if active.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                    let _ = write_response(
                        &stream,
                        &json!({
                            "ok": false,
                            "error": "too many connections",
                            "code": "unavailable"
                        }),
                    );
                    continue;
                }
                let daemon = daemon.clone();
                let stop_c = stop.clone();
                let active_c = active.clone();
                active_c.fetch_add(1, Ordering::SeqCst);
                let _ = std::thread::Builder::new()
                    .name("quickbar-ipc-conn".into())
                    .spawn(move || {
                        handle_connection(stream, &daemon, &stop_c);
                        active_c.fetch_sub(1, Ordering::SeqCst);
                    });
            }
            Err(e) => {
                if stop.load(Ordering::SeqCst) || daemon.is_shutdown_requested() {
                    break;
                }
                eprintln!("quickbar: IPC accept: {e}");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn peer_uid_ok(stream: &UnixStream) -> bool {
    #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
    {
        let mut uid: libc::uid_t = 0;
        let mut gid: libc::gid_t = 0;
        let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
        if rc != 0 {
            return false;
        }
        uid == unsafe { libc::getuid() }
    }
    #[cfg(not(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd")))]
    {
        // Linux: SO_PEERCRED via getsockopt would be ideal; allow same-user sockets by default.
        let _ = stream;
        true
    }
}

fn handle_connection(stream: UnixStream, daemon: &Daemon, stop: &AtomicBool) {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));

    let mut reader = BufReader::new(&stream);
    loop {
        if stop.load(Ordering::SeqCst) || daemon.is_shutdown_requested() {
            break;
        }
        match read_limited_line(&mut reader) {
            Ok(None) => break,
            Ok(Some(line)) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match parse_request(trimmed) {
                    Ok(req) if req.method == "subscribe" => {
                        if run_subscribe(&stream, daemon, &req).is_err() {
                            break;
                        }
                        // Subscribe connection becomes event-only; exit request loop.
                        break;
                    }
                    Ok(req) => {
                        let response = match dispatch(daemon, &req.method, req.params) {
                            Ok(v) => ok_response(req.id, v),
                            Err(err) => err_response(req.id, &err.message, err.code),
                        };
                        if write_response(&stream, &response).is_err() {
                            break;
                        }
                        if req.method == "shutdown" {
                            break;
                        }
                    }
                    Err(err) => {
                        let response = err_response(None, &err.message, err.code);
                        let _ = write_response(&stream, &response);
                        if err.code == "too_large" || err.code == "invalid_json" {
                            break;
                        }
                    }
                }
            }
            Err(err) => {
                let response = err_response(None, &err.message, err.code);
                let _ = write_response(&stream, &response);
                break;
            }
        }
    }
}

fn run_subscribe(stream: &UnixStream, daemon: &Daemon, req: &Request) -> Result<(), ()> {
    let wanted: Vec<String> = req
        .params
        .get("events")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_else(|| {
            vec![
                "tools-changed".into(),
                "creator-event".into(),
                "creator-changed".into(),
                "prefs-changed".into(),
                "status-changed".into(),
                "ollama-pull-progress".into(),
            ]
        });
    let rx = daemon.events().subscribe();
    let ack = ok_response(
        req.id.clone(),
        json!({ "subscribed": wanted.clone() }),
    );
    write_response(stream, &ack).map_err(|_| ())?;

    while let Ok(frame) = rx.recv() {
        if daemon.is_shutdown_requested() {
            break;
        }
        if !wanted.is_empty() && !wanted.iter().any(|e| e == &frame.event) {
            continue;
        }
        let value = serde_json::to_value(&frame).unwrap_or(Value::Null);
        if write_response(stream, &value).is_err() {
            break;
        }
    }
    Ok(())
}

fn read_limited_line(reader: &mut BufReader<&UnixStream>) -> Result<Option<String>, DispatchError> {
    let mut buf = Vec::new();
    loop {
        let mut byte = [0u8; 1];
        match reader.read(&mut byte) {
            Ok(0) => {
                if buf.is_empty() {
                    return Ok(None);
                }
                break;
            }
            Ok(_) => {
                if byte[0] == b'\n' {
                    break;
                }
                buf.push(byte[0]);
                if buf.len() > MAX_REQUEST_LINE {
                    return Err(DispatchError {
                        message: format!("request line exceeds {MAX_REQUEST_LINE} bytes"),
                        code: "too_large",
                    });
                }
            }
            Err(e) => {
                return Err(DispatchError {
                    message: format!("read: {e}"),
                    code: "timeout",
                });
            }
        }
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn write_response(mut stream: &UnixStream, value: &Value) -> Result<(), String> {
    let mut buf = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    buf.push(b'\n');
    stream.write_all(&buf).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct Request {
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

struct DispatchError {
    message: String,
    code: &'static str,
}

fn parse_request(line: &str) -> Result<Request, DispatchError> {
    serde_json::from_str(line).map_err(|e| DispatchError {
        message: format!("invalid JSON: {e}"),
        code: "invalid_json",
    })
}

fn ok_response(id: Option<Value>, result: Value) -> Value {
    let mut map = serde_json::Map::new();
    map.insert("ok".into(), Value::Bool(true));
    map.insert("result".into(), result);
    if let Some(id) = id {
        map.insert("id".into(), id);
    }
    Value::Object(map)
}

fn err_response(id: Option<Value>, message: &str, code: &str) -> Value {
    let mut map = serde_json::Map::new();
    map.insert("ok".into(), Value::Bool(false));
    map.insert("error".into(), Value::String(message.to_string()));
    map.insert("code".into(), Value::String(code.to_string()));
    if let Some(id) = id {
        map.insert("id".into(), id);
    }
    Value::Object(map)
}

fn dispatch(daemon: &Daemon, method: &str, params: Value) -> Result<Value, DispatchError> {
    dispatch_inner(daemon, method, params).map_err(|message| {
        let code = if message.starts_with("unknown method") {
            "unknown_method"
        } else if message.contains("required") || message.contains("must be") {
            "invalid_params"
        } else {
            "internal"
        };
        DispatchError { message, code }
    })
}

fn dispatch_inner(daemon: &Daemon, method: &str, params: Value) -> Result<Value, String> {
    match method {
        "ping" => Ok(json!({
            "service": "quickbar",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": 2,
            "pid": std::process::id(),
        })),
        "shutdown" => {
            daemon.request_shutdown();
            Ok(json!({ "ok": true }))
        }
        "list_tools" => ser(daemon.list_tools()),
        "search_tools" => {
            let query = params
                .get("query")
                .or_else(|| params.get("q"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let limit = params
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            ser(daemon.search_tools(query, limit))
        }
        "suggest_tools" => {
            let query = params
                .get("query")
                .or_else(|| params.get("q"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            ser(daemon.suggest_tools(query)?)
        }
        "suggest_cancel" => {
            daemon.suggest_cancel();
            ser(json!({ "ok": true }))
        }
        "ai_suggestions_get" | "get_ai_suggestions" => ser(daemon.get_ai_suggestions()),
        "list_suggestion_models" | "suggestion_models" => ser(daemon.list_suggestion_models()),
        "ai_suggestions_set" | "set_ai_suggestions" => {
            let provider = params
                .get("provider")
                .or_else(|| params.get("value"))
                .and_then(|v| v.as_str())
                .unwrap_or("off");
            ser(daemon.set_ai_suggestions(provider)?)
        }
        "list_llm_models" | "llm_models" => ser(daemon.list_llm_models()),
        "get_default_llm_model" | "default_llm_model_get" => ser(daemon.get_default_llm_model()),
        "set_default_llm_model" | "default_llm_model_set" => {
            let model = params
                .get("model")
                .or_else(|| params.get("value"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            ser(daemon.set_default_llm_model(model)?)
        }
        "get_agents" | "agents_status" | "list_agents" => ser(daemon.get_agents_status()),
        "refresh_agents" => ser(daemon.refresh_agents()),
        "get_agent_catalog" | "agent_catalog" => ser(daemon.get_agent_catalog()),
        "set_default_agent" | "default_agent_set" => {
            let agent = params
                .get("agent")
                .or_else(|| params.get("id"))
                .or_else(|| params.get("value"))
                .and_then(|v| v.as_str())
                .unwrap_or("pi");
            ser(daemon.set_default_agent(agent)?)
        }
        "set_default_effort" | "default_effort_set" => {
            let effort = params
                .get("effort")
                .or_else(|| params.get("value"))
                .and_then(|v| v.as_str())
                .unwrap_or("default");
            ser(daemon.set_default_effort(effort)?)
        }
        "set_agent_pi_enabled" | "agent_pi_enabled_set" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            ser(daemon.set_agent_pi_enabled(enabled)?)
        }
        "set_agent_enabled" | "agent_enabled_set" => {
            let agent = params
                .get("agent")
                .or_else(|| params.get("providerId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("pi");
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            ser(daemon.set_agent_enabled(agent, enabled)?)
        }
        "set_module_agent" | "module_agent_set" => {
            let module = params
                .get("module")
                .or_else(|| params.get("feature"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let value = params
                .get("value")
                .or_else(|| params.get("model"))
                .or_else(|| params.get("agent"))
                .and_then(|v| v.as_str())
                .unwrap_or("follow");
            ser(daemon.set_module_agent(module, value)?)
        }
        "set_module_agent_effort" | "module_agent_effort_set" => {
            let module = params
                .get("module")
                .or_else(|| params.get("feature"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let effort = params
                .get("effort")
                .and_then(|v| v.as_str())
                .unwrap_or("default");
            ser(daemon.set_module_agent_effort(module, effort)?)
        }
        "probe_agent" | "agent_probe" => {
            let agent = params
                .get("agent")
                .or_else(|| params.get("providerId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            ser(daemon.probe_agent(agent)?)
        }
        "list_agent_models" | "agent_models" => {
            let agent = params
                .get("agent")
                .or_else(|| params.get("providerId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("pi");
            ser(daemon.list_agent_models(agent)?)
        }
        "agent_effort_options" | "effort_options" => {
            let agent = params
                .get("agent")
                .or_else(|| params.get("providerId"))
                .and_then(|v| v.as_str())
                .unwrap_or("pi");
            let model = params
                .get("model")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            ser(daemon.agent_effort_options(agent, model))
        }
        "test_agent_connection" | "agent_test" => {
            let agent = params
                .get("agent")
                .or_else(|| params.get("providerId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            ser(daemon.test_agent_connection(agent)?)
        }
        "update_agent_provider_config" | "agent_provider_config_set" | "set_agent_provider_config" => {
            let agent = params
                .get("agent")
                .or_else(|| params.get("providerId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            ser(daemon.update_agent_provider_config(agent, &params)?)
        }
        "get_engines" | "engines_status" | "list_engines" => ser(daemon.get_engines_status()),
        "refresh_engines" => ser(daemon.refresh_engines()),
        "get_engine_catalog" | "engine_catalog" => ser(daemon.get_engine_catalog()),
        "probe_engine" | "engine_probe" => {
            let engine = params
                .get("engine")
                .or_else(|| params.get("engineId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            ser(daemon.probe_engine(engine)?)
        }
        "list_engine_models" | "engine_models" => {
            let engine = params
                .get("engine")
                .or_else(|| params.get("engineId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("splash");
            ser(daemon.list_engine_models(engine)?)
        }
        "engine_action" => {
            let engine = params
                .get("engine")
                .or_else(|| params.get("engineId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let action = params
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let model = params.get("model").and_then(|v| v.as_str());
            ser(daemon.engine_action(engine, action, model)?)
        }
        "set_engine_enabled" | "engine_enabled_set" => {
            let engine = params
                .get("engine")
                .or_else(|| params.get("engineId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            ser(daemon.set_engine_enabled(engine, enabled)?)
        }
        "set_engine_auto_start" | "engine_auto_start_set" => {
            let engine = params
                .get("engine")
                .or_else(|| params.get("engineId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let auto_start = params
                .get("autoStart")
                .or_else(|| params.get("auto_start"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ser(daemon.set_engine_auto_start(engine, auto_start)?)
        }
        "update_engine_config" | "engine_config_set" | "set_engine_config" => {
            let engine = params
                .get("engine")
                .or_else(|| params.get("engineId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            ser(daemon.update_engine_config(engine, &params)?)
        }
        "engine_logs" | "get_engine_logs" => {
            let engine = params
                .get("engine")
                .or_else(|| params.get("engineId"))
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("splash");
            ser(daemon.engine_logs_path(engine))
        }
        "suggestion_status" => ser(daemon.suggestion_provider_status()),
        "get_semantic_settings" | "semantic_settings_get" => ser(daemon.get_semantic_settings()),
        "refresh_semantic_settings" | "semantic_settings_refresh" => {
            ser(daemon.refresh_semantic_settings())
        }
        "set_semantic_settings" | "semantic_settings_set" => {
            let enabled = params.get("enabled").and_then(|v| v.as_bool());
            let embedding_model = params
                .get("embeddingModel")
                .or_else(|| params.get("embedding_model"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let embedding_keep_alive = params
                .get("embeddingKeepAlive")
                .or_else(|| params.get("embedding_keep_alive"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            ser(daemon.set_semantic_settings(enabled, embedding_model, embedding_keep_alive)?)
        }
        "pull_embedding_model" | "ollama_pull_embedding" => {
            let model = params
                .get("model")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            ser(daemon.pull_embedding_model(model)?)
        }
        "status" | "get_tool_status" => {
            let tool = params
                .get("tool")
                .or_else(|| params.get("toolId"))
                .or_else(|| params.get("tool_id"))
                .and_then(|t| t.as_str())
                .map(|s| s.to_string());
            ser(daemon.tool_status(tool.as_deref())?)
        }
        "models" | "list_splash_models" => {
            let tool = params
                .get("tool")
                .and_then(|t| t.as_str())
                .unwrap_or("splash");
            ser(daemon.list_models(tool)?)
        }
        "run" | "run_tool_action" => {
            let tool = req_tool_id(&params)?;
            let action = req_str(&params, "action")?;
            let model = params
                .get("model")
                .and_then(|m| m.as_str())
                .map(|s| s.to_string());
            let confirmed = params
                .get("confirmed")
                .and_then(|c| c.as_bool())
                .unwrap_or(false);
            let source = params
                .get("source")
                .and_then(|s| s.as_str())
                .map(crate::core::audit::ActionSource::parse)
                .unwrap_or(crate::core::audit::ActionSource::Ipc);
            ser(daemon.run_with_options(
                tool,
                action,
                model.as_deref(),
                source,
                confirmed,
            )?)
        }
        "audit" | "get_audit_tail" => {
            let limit = params
                .get("limit")
                .and_then(|n| n.as_u64())
                .unwrap_or(50) as usize;
            ser(daemon.audit_tail(limit)?)
        }
        "search_history" => {
            let query = params
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let limit = params
                .get("limit")
                .and_then(|n| n.as_u64())
                .map(|n| n as usize);
            let since_ts = params
                .get("sinceTs")
                .or_else(|| params.get("since_ts"))
                .and_then(|n| n.as_u64());
            ser(daemon.search_history(query, limit, since_ts)?)
        }
        "audit_clear" => {
            daemon.audit_clear()?;
            Ok(json!({ "ok": true }))
        }
        "metrics" | "get_metrics" => ser(daemon.metrics()),
        "permissions" | "get_permissions_report" => ser(daemon.permissions_report()),
        "pin" | "pin_tool" => {
            let tool = req_tool_id(&params)?;
            ser(daemon.pin(tool)?)
        }
        "unpin" | "unpin_tool" => {
            let tool = req_tool_id(&params)?;
            ser(daemon.unpin(tool)?)
        }
        "move" | "move_pinned_tool" => {
            let tool = req_tool_id(&params)?;
            let direction = req_str(&params, "direction")?;
            ser(daemon.move_pin(tool, direction)?)
        }
        "stats" | "usage_stats" => ser(daemon.stats()),
        "stats_clear" | "clear_usage_stats" => {
            daemon.clear_stats()?;
            Ok(json!({ "ok": true }))
        }
        "prefs" => ser(daemon.prefs_info()),
        "reset_prefs" | "prefs_reset" => {
            daemon.reset_prefs()?;
            Ok(json!({ "ok": true }))
        }
        "config_get" | "get_splash_config" => {
            let tool = params
                .get("tool")
                .and_then(|t| t.as_str())
                .map(|s| s.to_string());
            ser(daemon.splash_config(tool.as_deref())?)
        }
        "config_set" => {
            let key = req_str(&params, "key")?;
            let value = req_str(&params, "value")?;
            ser(daemon.config_set(key, value)?)
        }
        "config_unset" => {
            let key = req_str(&params, "key")?;
            ser(daemon.config_unset(key)?)
        }
        "splash_config_set" => {
            let models_root = params
                .get("modelsRoot")
                .or_else(|| params.get("models_root"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let draft_root = params
                .get("draftRoot")
                .or_else(|| params.get("draft_root"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let clear_models_root = params
                .get("clearModelsRoot")
                .or_else(|| params.get("clear_models_root"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let clear_draft_root = params
                .get("clearDraftRoot")
                .or_else(|| params.get("clear_draft_root"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ser(daemon.splash_config_set(
                models_root,
                draft_root,
                clear_models_root,
                clear_draft_root,
            )?)
        }
        "deps_status" | "get_deps_status" => ser(daemon.deps_status()),
        "doctor" | "get_doctor_report" => ser(daemon.doctor()),
        "health_summary" => Ok(daemon.health_summary()),
        "perf_record" => {
            let kind = params
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let duration_ms = params
                .get("durationMs")
                .or_else(|| params.get("duration_ms"))
                .and_then(json_i64)
                .ok_or_else(|| "params.durationMs integer required".to_string())?;
            let detail = params.get("detail").and_then(|v| v.as_str());
            crate::core::perf::record(kind, duration_ms, detail)?;
            Ok(json!({ "ok": true }))
        }
        "perf_summary" => {
            let kind = params
                .get("kind")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let since_ms = params
                .get("sinceMs")
                .or_else(|| params.get("since_ms"))
                .and_then(json_i64);
            let items = crate::core::perf::summary(kind, since_ms)?;
            Ok(json!({ "items": items }))
        }
        "deps_install" => {
            let pkg = params
                .get("package")
                .and_then(|p| p.as_str())
                .unwrap_or("splash");
            ser(daemon.install_dep(pkg))
        }
        "wizard_status" | "get_wizard_status" => ser(daemon.wizard_status()),
        "wizard_complete" | "set_wizard_completed" => {
            let completed = params
                .get("completed")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            ser(daemon.set_wizard_completed(completed)?)
        }
        "pi_status" | "get_pi_status" => ser(daemon.pi_status()),
        "pi_configure" | "configure_pi" => ser(daemon.pi_configure()?),
        "tools_dirs" | "get_tools_dirs" => ser(daemon.tools_dirs()),
        "autostart_get" | "get_autostart" => ser(daemon.get_autostart()?),
        "autostart_set" | "set_autostart" => {
            let enabled = params
                .get("enabled")
                .and_then(|e| e.as_bool())
                .ok_or_else(|| "params.enabled bool required".to_string())?;
            ser(daemon.set_autostart(enabled)?)
        }
        "theme_get" | "get_theme" => ser(daemon.get_theme()?),
        "theme_set" | "set_theme" => {
            let raw = req_str(&params, "preference").or_else(|_| req_str(&params, "theme"))?;
            let preference = crate::core::prefs::ThemePreference::parse(raw).ok_or_else(|| {
                format!("theme preference must be follow_system|light|dark, got {raw}")
            })?;
            ser(daemon.set_theme(preference)?)
        }
        "spotlight_opacity_get" | "get_spotlight_opacity" => {
            ser(daemon.get_spotlight_opacity())
        }
        "spotlight_opacity_set" | "set_spotlight_opacity" => {
            let percent = params
                .get("percent")
                .or_else(|| params.get("opacity"))
                .and_then(|v| v.as_u64())
                .ok_or_else(|| "params.percent u8 required (55–100)".to_string())?;
            if percent > 100 {
                return Err("params.percent must be 0–100".into());
            }
            ser(daemon.set_spotlight_opacity(percent as u8)?)
        }
        "shortcut_get" => {
            let kind = params
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("global");
            ser(daemon.shortcut_get(kind)?)
        }
        "shortcut_set" => {
            let kind = params
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("global");
            let accelerator = params
                .get("accelerator")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let clear = params
                .get("clear")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let restore_default = params
                .get("restoreDefault")
                .or_else(|| params.get("restore_default"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ser(daemon.shortcut_set(kind, accelerator, clear, restore_default)?)
        }
        "get_global_shortcut" => ser(daemon.shortcut_get("global")?),
        "set_global_shortcut" => {
            let accelerator = params
                .get("accelerator")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let clear = params
                .get("clear")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let restore_default = params
                .get("restoreDefault")
                .or_else(|| params.get("restore_default"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ser(daemon.shortcut_set("global", accelerator, clear, restore_default)?)
        }
        "get_creator_shortcut" => ser(daemon.shortcut_get("creator")?),
        "set_creator_shortcut" => {
            let accelerator = params
                .get("accelerator")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let clear = params
                .get("clear")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let restore_default = params
                .get("restoreDefault")
                .or_else(|| params.get("restore_default"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ser(daemon.shortcut_set("creator", accelerator, clear, restore_default)?)
        }
        "diagnostics_text" | "export_diagnostics" => {
            let version = params
                .get("appVersion")
                .or_else(|| params.get("app_version"))
                .and_then(|v| v.as_str())
                .unwrap_or(env!("CARGO_PKG_VERSION"));
            Ok(Value::String(daemon.diagnostics_text(version)))
        }
        "logs_tail" => {
            let file = params
                .get("file")
                .and_then(|v| v.as_str())
                .unwrap_or("daemon");
            let limit = params
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(80) as usize;
            let lines = match file {
                "crash" => crate::core::logging::tail_file(
                    &crate::core::logging::crash_log_path(),
                    limit,
                ),
                _ => crate::core::logging::tail_daemon_log(limit),
            };
            Ok(json!({ "file": file, "lines": lines }))
        }
        "get_creator_bootstrap" | "creator_bootstrap" => ser(daemon.creator_bootstrap()),
        "get_creator_providers" | "creator_providers" => ser(daemon.creator_providers()),
        "get_creator_draft" | "creator_draft" => ser(daemon.creator_draft()),
        "creator_start" => {
            let provider = req_str(&params, "provider")?;
            let prompt = req_str(&params, "prompt")?;
            let runtime_pref = params
                .get("runtime")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let tool_id_hint = params
                .get("toolId")
                .or_else(|| params.get("tool_id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let name_hint = params
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let model = params
                .get("model")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let timeout_secs = params
                .get("timeoutSecs")
                .or_else(|| params.get("timeout_secs"))
                .and_then(|v| v.as_u64());
            let retry_errors = params
                .get("retryErrors")
                .or_else(|| params.get("retry_errors"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            ser(daemon.creator_start(
                provider,
                prompt,
                runtime_pref,
                tool_id_hint,
                name_hint,
                model,
                timeout_secs,
                retry_errors,
            )?)
        }
        "creator_cancel" => ser(daemon.creator_cancel()),
        "creator_discard" => ser(daemon.creator_discard()),
        "creator_retry" => ser(daemon.creator_retry()?),
        "creator_test" => {
            let action = params
                .get("action")
                .and_then(|v| v.as_str());
            ser(daemon.creator_test(action)?)
        }
        "creator_install" => {
            let force = params
                .get("force")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ser(daemon.creator_install(force)?)
        }
        "reload" | "reload_tools" => ser(daemon.reload()?),
        "load_errors" => ser(daemon.load_errors()),
        "tooldev_validate" => {
            let path = req_str(&params, "path")?;
            ser(daemon.tooldev_validate(std::path::Path::new(path))?)
        }
        "tooldev_test" => {
            let path = req_str(&params, "path")?;
            let action = params
                .get("action")
                .and_then(|a| a.as_str())
                .map(|s| s.to_string());
            let all_actions = params
                .get("all_actions")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let yes = params
                .get("yes")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let opts = crate::core::tooldev::TestOptions {
                action,
                all_actions,
                yes,
            };
            ser(daemon.tooldev_test(std::path::Path::new(path), &opts)?)
        }
        "tooldev_install" => {
            let path = req_str(&params, "path")?;
            let dir = params
                .get("dir")
                .and_then(|d| d.as_str())
                .unwrap_or("home");
            let force = params
                .get("force")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            Ok(daemon.tooldev_install(std::path::Path::new(path), dir, force)?)
        }
        "tooldev_uninstall" | "uninstall_user_tool" => {
            let id = req_str(&params, "id")?;
            let force = params
                .get("force")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            Ok(daemon.tooldev_uninstall(id, force)?)
        }
        "update_tool_metadata" => {
            let id = req_str(&params, "id")?;
            let name = req_str(&params, "name")?;
            let group = params.get("group").and_then(|v| v.as_str());
            let icon = params.get("icon").and_then(|v| v.as_str());
            let description = params.get("description").and_then(|v| v.as_str());
            let keywords = params
                .get("keywords")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let aliases = params
                .get("aliases")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(daemon.update_tool_metadata(
                id,
                name,
                group,
                icon,
                description,
                keywords,
                aliases,
            )?)
        }
        "tooldev_templates" => Ok(daemon.tooldev_templates()),
        "tooldev_scaffold" => {
            let name = req_str(&params, "name")?;
            let runtime = req_str(&params, "runtime")?;
            let dir = params
                .get("dir")
                .and_then(|d| d.as_str())
                .map(|s| s.to_string());
            let force = params
                .get("force")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            Ok(daemon.tooldev_scaffold(name, runtime, dir.as_deref(), force)?)
        }

        // --- v0.7 capabilities / automation / chat / intent ---
        "capabilities_list" | "list_capabilities" => {
            let query = params
                .get("query")
                .or_else(|| params.get("q"))
                .and_then(|v| v.as_str());
            ser(daemon.capabilities_list(query))
        }
        "capabilities_show" | "show_capability" | "capability_show" => {
            let id = req_str(&params, "id")?;
            ser(daemon.capabilities_show(id)?)
        }
        "ai_guide" => ser(daemon.capability_ai_guide()),
        "capability_invoke" | "invoke_capability" => {
            let id = req_str(&params, "id")
                .or_else(|_| req_str(&params, "capability"))?;
            let args = params
                .get("args")
                .cloned()
                .unwrap_or(json!({}));
            let confirmed = params
                .get("confirmed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let unattended = params
                .get("unattended")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let ai = params.get("ai").and_then(|v| v.as_bool()).unwrap_or(false);
            let allowed = params
                .get("allowedCapabilities")
                .or_else(|| params.get("allowed_capabilities"))
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                });
            let provider_id = params
                .get("providerId")
                .or_else(|| params.get("provider_id"))
                .or_else(|| params.get("provider"))
                .and_then(|v| v.as_str());
            let confirmation_token = params
                .get("confirmationToken")
                .or_else(|| params.get("confirmation_token"))
                .or_else(|| params.get("token"))
                .and_then(|v| v.as_str());
            let automation_id = params
                .get("automationId")
                .or_else(|| params.get("automation_id"))
                .and_then(|v| v.as_str());
            let run_id = params
                .get("runId")
                .or_else(|| params.get("run_id"))
                .and_then(|v| v.as_str());
            ser(daemon.capability_invoke_full(
                id,
                args,
                allowed.as_deref(),
                unattended || ai,
                confirmed,
                provider_id,
                crate::core::automation::InvokeExtras {
                    confirmation_token,
                    automation_id,
                    run_id,
                    automation_gate: false,
                },
            ))
        }
        "chat_context" | "get_chat_context" => ser(daemon.chat_context()),
        "get_agent_permissions" | "agent_permissions_get" => ser(daemon.get_agent_permissions()),
        "set_agent_permissions" | "agent_permissions_set" => {
            let default_mode = params
                .get("defaultMode")
                .or_else(|| params.get("default_mode"))
                .and_then(|v| v.as_str());
            let overrides = params.get("overrides");
            ser(daemon.set_agent_permissions(default_mode, overrides)?)
        }
        "automation_list" | "list_automations" => ser(daemon.automation_list()?),
        "automation_show" | "show_automation" => {
            let id = req_str(&params, "id")?;
            ser(daemon.automation_show(id)?)
        }
        "automation_create" | "create_automation" => {
            let name = req_str(&params, "name")?;
            let prompt = req_str(&params, "prompt")?;
            let id = params
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let enabled = params.get("enabled").and_then(|v| v.as_bool());
            let trigger = params
                .get("trigger")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok());
            let agent = params
                .get("agent")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok());
            let results_to = params
                .get("resultsTo")
                .or_else(|| params.get("results_to"))
                .and_then(|v| v.as_str())
                .and_then(crate::core::automation::ResultsTo::parse);
            let precheck = params
                .get("precheck")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let missed = params
                .get("missedRunPolicy")
                .or_else(|| params.get("missed_run_policy"))
                .and_then(|v| v.as_str())
                .and_then(crate::core::automation::MissedRunPolicy::parse);
            let grace = params
                .get("missedRunGraceMinutes")
                .or_else(|| params.get("missed_run_grace_minutes"))
                .and_then(|v| v.as_u64());
            let timeout = params
                .get("timeoutSecs")
                .or_else(|| params.get("timeout_secs"))
                .and_then(|v| v.as_u64());
            let overwrite = params
                .get("overwrite")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ser(daemon.automation_create(crate::core::automation::CreateAutomationInput {
                id,
                name: name.to_string(),
                prompt: prompt.to_string(),
                enabled,
                trigger,
                agent,
                results_to,
                precheck,
                missed_run_policy: missed,
                missed_run_grace_minutes: grace,
                timeout_secs: timeout,
                overwrite,
            })?)
        }
        "automation_update" | "update_automation" => {
            let id = req_str(&params, "id")?;
            let mut patch = params.clone();
            if let Some(obj) = patch.as_object_mut() {
                obj.remove("id");
            }
            ser(daemon.automation_update(id, patch)?)
        }
        "automation_delete" | "delete_automation" => {
            let id = req_str(&params, "id")?;
            ser(json!({ "ok": daemon.automation_delete(id)? }))
        }
        "automation_enable" | "enable_automation" => {
            let id = req_str(&params, "id")?;
            ser(daemon.automation_set_enabled(id, true)?)
        }
        "automation_disable" | "disable_automation" => {
            let id = req_str(&params, "id")?;
            ser(daemon.automation_set_enabled(id, false)?)
        }
        "automation_run" | "run_automation" => {
            let id = req_str(&params, "id")?;
            let manual = params
                .get("manual")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            ser(daemon.automation_run(id, manual)?)
        }
        "automation_cancel_run" | "automation_cancel" | "cancel_automation_run" => {
            let run_id = req_str(&params, "runId").or_else(|_| req_str(&params, "run_id"))?;
            ser(daemon.automation_cancel_run(run_id)?)
        }
        "automation_confirm_run" | "confirm_automation_run" => {
            let run_id = req_str(&params, "runId").or_else(|_| req_str(&params, "run_id"))?;
            let capability_id = req_str(&params, "capabilityId")
                .or_else(|_| req_str(&params, "capability_id"))
                .or_else(|_| req_str(&params, "capability"))?;
            let confirmation_token = req_str(&params, "confirmationToken")
                .or_else(|_| req_str(&params, "confirmation_token"))
                .or_else(|_| req_str(&params, "token"))?;
            ser(daemon.automation_confirm_run(run_id, capability_id, confirmation_token)?)
        }
        "automation_runs" | "list_automation_runs" => {
            let id = params
                .get("id")
                .or_else(|| params.get("automationId"))
                .or_else(|| params.get("automation_id"))
                .and_then(|v| v.as_str());
            let limit = params
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(30) as usize;
            ser(daemon.automation_runs(id, limit)?)
        }
        "automation_draft" | "draft_automation" => {
            let query = req_str(&params, "query").or_else(|_| req_str(&params, "prompt"))?;
            Ok(daemon.automation_draft(query))
        }
        "route_intent" | "intent_route" => {
            let query = req_str(&params, "query").or_else(|_| req_str(&params, "q"))?;
            ser(daemon.route_intent(query))
        }
        "chat_list" | "list_chats" => {
            let query = params.get("query").and_then(|v| v.as_str());
            ser(daemon.chat_list(query)?)
        }
        "chat_show" | "show_chat" => {
            let id = req_str(&params, "id")?;
            let include_superseded = params
                .get("includeSuperseded")
                .or_else(|| params.get("include_superseded"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ser(daemon.chat_show(id, include_superseded)?)
        }
        "chat_supersede_message" | "supersede_chat_message" => {
            let id = req_str(&params, "id")?;
            let ordinal = req_i64(&params, "ordinal")?;
            let superseded_by = params
                .get("supersededBy")
                .or_else(|| params.get("superseded_by"))
                .and_then(|v| v.as_i64())
                .ok_or_else(|| "params.supersededBy integer required".to_string())?;
            daemon.chat_supersede_message(id, ordinal, superseded_by)?;
            ser(json!({ "ok": true }))
        }
        "chat_new" | "new_chat" => {
            let model = params
                .get("model")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let effort = params
                .get("effort")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            ser(daemon.chat_new(model, effort)?)
        }
        "chat_delete" | "delete_chat" => {
            let id = req_str(&params, "id")?;
            ser(json!({ "ok": daemon.chat_delete(id)? }))
        }
        "chat_rename" | "rename_chat" => {
            let id = req_str(&params, "id")?;
            let title = req_str(&params, "title")?;
            ser(daemon.chat_rename(id, title)?)
        }
        "chat_search" | "search_chats" => {
            let query = params
                .get("query")
                .or_else(|| params.get("q"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let limit = params
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(20) as usize;
            ser(daemon.chat_search(query, limit)?)
        }
        "chat_clear" | "clear_chat" => {
            let id = req_str(&params, "id")?;
            ser(daemon.chat_clear(id)?)
        }
        "chat_set_model" => {
            let id = req_str(&params, "id")?;
            let model = req_str(&params, "model")?;
            ser(daemon.chat_set_model(id, model)?)
        }
        "chat_set_effort" => {
            let id = req_str(&params, "id")?;
            let effort = req_str(&params, "effort")?;
            ser(daemon.chat_set_effort(id, effort)?)
        }
        "chat_append" => {
            let id = req_str(&params, "id")?;
            let role = params
                .get("role")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            let content = req_str(&params, "content")?;
            ser(daemon.chat_append(id, role, content)?)
        }
        "chat_log_event" => {
            let id = req_str(&params, "id")?;
            let kind = req_str(&params, "kind")?;
            let role = params.get("role").and_then(|v| v.as_str());
            let content = params.get("content").and_then(|v| v.as_str());
            let payload = params.get("payload");
            ser(daemon.chat_log_event(id, kind, role, content, payload)?)
        }
        "chat_complete" => {
            let id = req_str(&params, "id")?;
            let message = req_str(&params, "message")
                .or_else(|_| req_str(&params, "content"))?;
            let model = params.get("model").and_then(|v| v.as_str());
            ser(daemon.chat_complete(id, message, model)?)
        }

        other => Err(format!("unknown method: {other}")),
    }
}

fn req_str<'a>(params: &'a Value, key: &str) -> Result<&'a str, String> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("params.{key} string required"))
}

fn json_i64(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_u64().and_then(|n| i64::try_from(n).ok()))
}

fn req_i64(params: &Value, key: &str) -> Result<i64, String> {
    params
        .get(key)
        .and_then(|v| v.as_i64())
        .ok_or_else(|| format!("params.{key} integer required"))
}

fn req_tool_id<'a>(params: &'a Value) -> Result<&'a str, String> {
    params
        .get("tool")
        .or_else(|| params.get("toolId"))
        .or_else(|| params.get("tool_id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "params.tool string required".into())
}

fn ser<T: serde::Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;
    use crate::core::ToolsPaths;
    use std::io::BufRead;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    fn with_temp_daemon<R>(f: impl FnOnce(Arc<Daemon>, PathBuf) -> R) -> R {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "qb-ipc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let prev = std::env::var_os("QUICKBAR_DATA");
        std::env::set_var("QUICKBAR_DATA", &tmp);
        crate::core::store::sqlite::reset_for_tests();
        let paths = ToolsPaths::resolve();
        let daemon = Arc::new(Daemon::new(paths));
        let out = f(daemon, tmp.clone());
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_DATA", v),
            None => std::env::remove_var("QUICKBAR_DATA"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
        out
    }

    fn rpc(sock: &std::path::Path, req: Value) -> Value {
        let mut stream = UnixStream::connect(sock).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut buf = serde_json::to_vec(&req).unwrap();
        buf.push(b'\n');
        stream.write_all(&buf).unwrap();
        stream.flush().unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        serde_json::from_str(line.trim()).unwrap()
    }

    #[test]
    fn ping_v1_and_id_echo() {
        with_temp_daemon(|daemon, _| {
            let server = start(daemon).expect("ipc start");
            let sock = std::path::PathBuf::from(&server.info.socket);
            let v1 = rpc(&sock, json!({"method":"ping","params":{}}));
            assert_eq!(v1["ok"], true);
            assert_eq!(v1["result"]["service"], "quickbar");
            assert_eq!(v1["result"]["protocol"], 2);
            assert!(v1.get("id").is_none());

            let v2 = rpc(
                &sock,
                json!({"id":"req-1","method":"ping","params":{}}),
            );
            assert_eq!(v2["ok"], true);
            assert_eq!(v2["id"], "req-1");
            drop(server);
        });
    }

    #[test]
    fn unknown_method_and_aliases() {
        with_temp_daemon(|daemon, _| {
            let server = start(daemon.clone()).expect("ipc start");
            let sock = std::path::PathBuf::from(&server.info.socket);
            let bad = rpc(&sock, json!({"method":"nope","params":{}}));
            assert_eq!(bad["ok"], false);
            assert_eq!(bad["code"], "unknown_method");

            for method in [
                "get_creator_bootstrap",
                "get_creator_providers",
                "get_creator_draft",
                "creator_cancel",
                "shortcut_get",
                "get_global_shortcut",
                "get_creator_shortcut",
                "reset_prefs",
                "diagnostics_text",
                "get_deps_status",
                "get_doctor_report",
                "health_summary",
                "perf_record",
                "perf_summary",
                "reload_tools",
                "list_splash_models",
                "get_splash_config",
            ] {
                let resp = rpc(&sock, json!({"method": method, "params": {}}));
                assert_ne!(
                    resp.get("code").and_then(|c| c.as_str()),
                    Some("unknown_method"),
                    "method {method} should be known: {resp}"
                );
            }
            drop(server);
        });
    }

    #[test]
    fn subscribe_receives_tools_changed() {
        with_temp_daemon(|daemon, _| {
            let server = start(daemon.clone()).expect("ipc start");
            let sock = std::path::PathBuf::from(&server.info.socket);

            let mut stream = UnixStream::connect(&sock).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let req = json!({
                "id": "sub-1",
                "method": "subscribe",
                "params": { "events": ["tools-changed", "prefs-changed"] }
            });
            let mut buf = serde_json::to_vec(&req).unwrap();
            buf.push(b'\n');
            stream.write_all(&buf).unwrap();
            stream.flush().unwrap();

            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let ack: Value = serde_json::from_str(line.trim()).unwrap();
            assert_eq!(ack["ok"], true);
            assert_eq!(ack["id"], "sub-1");

            daemon.set_theme(crate::core::prefs::ThemePreference::Dark).unwrap();
            let _ = daemon.reload();

            let mut got_tools = false;
            let mut got_prefs = false;
            for _ in 0..10 {
                line.clear();
                if reader.read_line(&mut line).is_err() {
                    break;
                }
                if line.trim().is_empty() {
                    continue;
                }
                let frame: Value = serde_json::from_str(line.trim()).unwrap();
                match frame.get("event").and_then(|e| e.as_str()) {
                    Some("tools-changed") => got_tools = true,
                    Some("prefs-changed") => got_prefs = true,
                    _ => {}
                }
                if got_tools && got_prefs {
                    break;
                }
            }
            assert!(got_tools || got_prefs, "expected at least one subscribed event");
            drop(server);
        });
    }

    #[test]
    fn rejects_oversized_line() {
        with_temp_daemon(|daemon, _| {
            let server = start(daemon).expect("ipc start");
            let sock = std::path::PathBuf::from(&server.info.socket);
            let mut stream = UnixStream::connect(&sock).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let huge = "x".repeat(MAX_REQUEST_LINE + 8);
            stream.write_all(huge.as_bytes()).unwrap();
            stream.write_all(b"\n").unwrap();
            stream.flush().unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let resp: Value = serde_json::from_str(line.trim()).unwrap();
            assert_eq!(resp["ok"], false);
            assert_eq!(resp["code"], "too_large");
            drop(server);
        });
    }

    #[test]
    fn creator_start_validates_provider() {
        with_temp_daemon(|daemon, _| {
            let server = start(daemon).expect("ipc start");
            let sock = std::path::PathBuf::from(&server.info.socket);
            let resp = rpc(
                &sock,
                json!({
                    "method": "creator_start",
                    "params": { "provider": "no-such-provider", "prompt": "hi" }
                }),
            );
            assert_eq!(resp["ok"], false);
            drop(server);
        });
    }

    #[test]
    fn chat_session_effort_persists_and_settings_do_not_rewrite() {
        with_temp_daemon(|daemon, tmp| {
            let server = start(daemon).expect("ipc start");
            let sock = std::path::PathBuf::from(&server.info.socket);

            let a = rpc(
                &sock,
                json!({"method":"chat_new","params":{"model":"pi:splash/a","effort":"default"}}),
            );
            assert_eq!(a["ok"], true, "{a}");
            let a_id = a["result"]["id"].as_str().unwrap().to_string();
            assert_eq!(a["result"]["effort"], "default");

            let b = rpc(
                &sock,
                json!({"method":"chat_new","params":{"model":"pi:splash/b","effort":"high"}}),
            );
            assert_eq!(b["ok"], true, "{b}");
            let b_id = b["result"]["id"].as_str().unwrap().to_string();
            assert_ne!(a_id, b_id, "sessions created in the same millisecond must not share an id");
            assert_eq!(b["result"]["effort"], "high");

            let show_a = rpc(&sock, json!({"method":"chat_show","params":{"id": a_id}}));
            let show_b = rpc(&sock, json!({"method":"chat_show","params":{"id": b_id}}));
            assert_eq!(show_a["result"]["effort"], "default");
            assert_eq!(show_b["result"]["effort"], "high");

            let effort_set = rpc(
                &sock,
                json!({"method":"set_module_agent_effort","params":{"module":"chat","effort":"low"}}),
            );
            assert_eq!(effort_set["ok"], true, "{effort_set}");

            let show_a2 = rpc(&sock, json!({"method":"chat_show","params":{"id": a_id}}));
            let show_b2 = rpc(&sock, json!({"method":"chat_show","params":{"id": b_id}}));
            assert_eq!(show_a2["result"]["effort"], "default");
            assert_eq!(show_b2["result"]["effort"], "high");

            let c = rpc(&sock, json!({"method":"chat_new","params":{}}));
            assert_eq!(c["ok"], true, "{c}");
            assert_eq!(c["result"]["effort"], "low");

            let shown_a = rpc(&sock, json!({"method":"chat_show","params":{"id": a_id}}));
            let shown_b = rpc(&sock, json!({"method":"chat_show","params":{"id": b_id}}));
            assert_eq!(shown_a["result"]["effort"], "default");
            assert_eq!(shown_b["result"]["effort"], "high");
            assert!(tmp.join("state.db").exists());

            drop(server);
        });
    }
}
