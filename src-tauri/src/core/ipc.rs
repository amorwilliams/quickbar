//! Unix domain socket IPC for the tray daemon (newline-delimited JSON).
use crate::core::daemon::Daemon;
use crate::core::paths::{resolve_data_dir, socket_path};
use crate::core::runtime::{clear_socket_file, write_runtime, RuntimeInfo};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct IpcServer {
    pub info: RuntimeInfo,
    socket: PathBuf,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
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
    };
    write_runtime(&info)?;

    let stop = Arc::new(AtomicBool::new(false));
    let stop_t = stop.clone();
    let sock_t = sock.clone();
    let handle = std::thread::Builder::new()
        .name("quickbar-ipc".into())
        .spawn(move || accept_loop(listener, daemon, stop_t, sock_t))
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
) {
    let _ = listener.set_nonblocking(false);
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let daemon = daemon.clone();
                let _ = std::thread::Builder::new()
                    .name("quickbar-ipc-conn".into())
                    .spawn(move || handle_connection(stream, &daemon));
            }
            Err(e) => {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                eprintln!("quickbar: IPC accept: {e}");
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
}

fn handle_connection(stream: UnixStream, daemon: &Daemon) {
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match dispatch_line(daemon, trimmed) {
            Ok(v) => json!({ "ok": true, "result": v }),
            Err(msg) => json!({ "ok": false, "error": msg }),
        };
        if write_response(&stream, &response).is_err() {
            break;
        }
    }
}

fn write_response(mut stream: &UnixStream, value: &Value) -> Result<(), String> {
    let mut buf = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    buf.push(b'\n');
    stream.write_all(&buf).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct Request {
    method: String,
    #[serde(default)]
    params: Value,
}

fn dispatch_line(daemon: &Daemon, line: &str) -> Result<Value, String> {
    let req: Request = serde_json::from_str(line).map_err(|e| format!("invalid JSON: {e}"))?;
    dispatch(daemon, &req.method, req.params)
}

fn dispatch(daemon: &Daemon, method: &str, params: Value) -> Result<Value, String> {
    match method {
        "ping" => Ok(json!({ "service": "quickbar" })),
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
        "status" => {
            let tool = params
                .get("tool")
                .and_then(|t| t.as_str())
                .map(|s| s.to_string());
            ser(daemon.tool_status(tool.as_deref())?)
        }
        "models" => {
            let tool = params
                .get("tool")
                .and_then(|t| t.as_str())
                .unwrap_or("splash");
            ser(daemon.list_models(tool)?)
        }
        "run" => {
            let tool = req_str(&params, "tool")?;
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
        "audit" => {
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
        "metrics" => ser(daemon.metrics()),
        "permissions" => ser(daemon.permissions_report()),
        "pin" => {
            let tool = req_str(&params, "tool")?;
            ser(daemon.pin(tool)?)
        }
        "unpin" => {
            let tool = req_str(&params, "tool")?;
            ser(daemon.unpin(tool)?)
        }
        "move" => {
            let tool = req_str(&params, "tool")?;
            let direction = req_str(&params, "direction")?;
            ser(daemon.move_pin(tool, direction)?)
        }
        "stats" => ser(daemon.stats()),
        "stats_clear" => {
            daemon.clear_stats()?;
            Ok(json!({ "ok": true }))
        }
        "prefs" => ser(daemon.prefs_info()),
        "config_get" => {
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
        "deps_status" => ser(daemon.deps_status()),
        "doctor" => ser(daemon.doctor()),
        "deps_install" => {
            let pkg = params
                .get("package")
                .and_then(|p| p.as_str())
                .unwrap_or("splash");
            ser(daemon.install_dep(pkg))
        }
        "wizard_status" => ser(daemon.wizard_status()),
        "wizard_complete" => {
            let completed = params
                .get("completed")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            ser(daemon.set_wizard_completed(completed)?)
        }
        "pi_status" => ser(daemon.pi_status()),
        "pi_configure" => ser(daemon.pi_configure()?),
        "tools_dirs" => ser(daemon.tools_dirs()),
        "autostart_get" => ser(daemon.get_autostart()?),
        "autostart_set" => {
            let enabled = params
                .get("enabled")
                .and_then(|e| e.as_bool())
                .ok_or_else(|| "params.enabled bool required".to_string())?;
            ser(daemon.set_autostart(enabled)?)
        }
        "theme_get" => ser(daemon.get_theme()?),
        "theme_set" => {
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
        "reload" => ser(daemon.reload()?),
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
        other => Err(format!("unknown method: {other}")),
    }
}

fn req_str<'a>(params: &'a Value, key: &str) -> Result<&'a str, String> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("params.{key} string required"))
}

fn ser<T: serde::Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}
