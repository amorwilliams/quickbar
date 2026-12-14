//! Native Splash service management (no shell wrappers, never launches `pi`).

use crate::core::registry::{Tool, ToolAction};
use crate::core::status::{StatusKind, ToolRuntimeStatus};
use parking_lot::Mutex;
use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use thiserror::Error;

const DEFAULT_PORT: u16 = 11435;
const PID_FILE: &str = "/tmp/quickbar-splash.pid";
const READY_TIMEOUT: Duration = Duration::from_secs(240);
const POLL_INTERVAL: Duration = Duration::from_millis(500);

static MANAGED_PID: Mutex<Option<u32>> = Mutex::new(None);

#[derive(Debug, Error)]
pub enum SplashError {
    #[error("{0}")]
    Message(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct SplashInfo {
    pub running: bool,
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_gb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_limit_gb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu_share_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_pressure: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thermal_state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pids: Option<Vec<u32>>,
}

pub fn is_splash_tool(tool: &Tool) -> bool {
    tool.plugin.as_deref() == Some("splash")
        || (tool.tool_type == crate::core::registry::ToolType::Builtin && tool.id == "splash")
}

pub fn port_of(tool: &Tool) -> u16 {
    tool.port.unwrap_or(DEFAULT_PORT)
}

pub fn probe(tool: &Tool) -> ToolRuntimeStatus {
    let info = probe_info(tool);
    if info.running {
        let mut detail_parts = Vec::new();
        if let Some(m) = &info.model {
            detail_parts.push(m.clone());
        }
        if let Some(ctx) = info.context_length {
            detail_parts.push(format!("{}K ctx", ctx / 1024));
        }
        if let Some(mem) = info.memory_gb {
            detail_parts.push(format!("{mem:.1} GB"));
        }
        let model = info.model.clone();
        ToolRuntimeStatus {
            tool_id: tool.id.clone(),
            kind: StatusKind::Running,
            label: "运行中".into(),
            detail: if detail_parts.is_empty() {
                None
            } else {
                Some(detail_parts.join(" · "))
            },
            model,
            extras: Some(serde_json::to_value(&info).unwrap_or_default()),
        }
    } else {
        ToolRuntimeStatus {
            tool_id: tool.id.clone(),
            kind: StatusKind::Stopped,
            label: "已停止".into(),
            detail: None,
            model: None,
            extras: Some(serde_json::to_value(&info).unwrap_or_default()),
        }
    }
}

pub fn probe_info(tool: &Tool) -> SplashInfo {
    let port = port_of(tool);
    let base = format!("http://127.0.0.1:{port}");
    let models_body = http_get_noproxy(&format!("{base}/v1/models"), Duration::from_secs(2));
    let Ok(models_body) = models_body else {
        return SplashInfo {
            running: false,
            port,
            model: None,
            model_label: None,
            context_length: None,
            memory_gb: None,
            memory_limit_gb: None,
            gpu_share_percent: None,
            memory_pressure: None,
            thermal_state: None,
            log_path: None,
            pids: find_splash_pids().ok().filter(|p| !p.is_empty()),
        };
    };

    let model = extract_model_id(&models_body);
    let context_from_models = extract_context_length(&models_body);
    let status_body = http_get_noproxy(&format!("{base}/status"), Duration::from_secs(2)).ok();
    let status_json: Option<serde_json::Value> =
        status_body.and_then(|b| serde_json::from_str(&b).ok());

    let context_length = context_from_models.or_else(|| {
        status_json
            .as_ref()
            .and_then(|v| v.get("maximum_context_tokens"))
            .and_then(|v| v.as_u64())
    });

    let memory_gb = status_json
        .as_ref()
        .and_then(|v| v.pointer("/memory_actual/current_bytes"))
        .and_then(|v| v.as_f64())
        .map(|b| b / 1e9);
    let memory_limit_gb = status_json
        .as_ref()
        .and_then(|v| v.pointer("/memory_governor/limit_bytes"))
        .and_then(|v| v.as_f64())
        .map(|b| b / 1e9);
    let gpu_share_percent = status_json
        .as_ref()
        .and_then(|v| v.pointer("/gpu_share/percent"))
        .and_then(|v| v.as_f64());
    let memory_pressure = status_json
        .as_ref()
        .and_then(|v| v.get("memory_pressure"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let thermal_state = status_json
        .as_ref()
        .and_then(|v| v.get("thermal_state"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let short = model
        .as_ref()
        .and_then(|m| m.rsplit('/').next())
        .unwrap_or("splash");
    let log_path = {
        let p = format!("/tmp/splash-{short}.log");
        if Path::new(&p).exists() {
            Some(p)
        } else {
            None
        }
    };

    let model_label = model.as_ref().and_then(|mid| {
        tool.models
            .iter()
            .find(|m| &m.model == mid)
            .map(|m| m.label.clone())
            .or_else(|| {
                tool.models
                    .iter()
                    .find(|m| mid.ends_with(&m.id) || mid.contains(&m.id))
                    .map(|m| m.label.clone())
            })
    });

    SplashInfo {
        running: true,
        port,
        model,
        model_label,
        context_length,
        memory_gb,
        memory_limit_gb,
        gpu_share_percent,
        memory_pressure,
        thermal_state,
        log_path,
        pids: find_splash_pids().ok().filter(|p| !p.is_empty()),
    }
}

pub fn run_action(tool: &Tool, action: &ToolAction) -> Result<String, SplashError> {
    if action.id == "stop" {
        stop(tool)?;
        return Ok("Splash 服务已停止。".into());
    }

    let model_key = action
        .model
        .as_deref()
        .ok_or_else(|| SplashError::Message(format!("action `{}` missing model", action.id)))?;
    start(tool, model_key)
}

pub fn start(tool: &Tool, model_key: &str) -> Result<String, SplashError> {
    let spec = tool
        .models
        .iter()
        .find(|m| m.id == model_key || m.model == model_key || m.model.ends_with(model_key))
        .ok_or_else(|| SplashError::Message(format!("unknown splash model: {model_key}")))?
        .clone();

    let port = port_of(tool);
    let current = current_model(port);

    if current.as_deref() == Some(spec.model.as_str()) {
        return Ok(format!("Splash already running ({})", spec.model));
    }

    if current.is_some() {
        stop(tool)?;
        thread::sleep(Duration::from_millis(400));
    }

    let binary = resolve_splash_binary(tool)?;
    let short = spec
        .model
        .rsplit('/')
        .next()
        .unwrap_or(spec.id.as_str())
        .to_string();
    let log_path = format!("/tmp/splash-{short}.log");

    {
        let mut header = File::create(&log_path)
            .map_err(|e| SplashError::Message(format!("truncate log {log_path}: {e}")))?;
        let _ = writeln!(
            header,
            "===== quickbar splash start {} @ {} =====",
            spec.model,
            chrono_like_now()
        );
    }
    let log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| SplashError::Message(format!("open log {log_path}: {e}")))?;
    let log_err = log_file
        .try_clone()
        .map_err(|e| SplashError::Message(format!("clone log: {e}")))?;

    let mut cmd = Command::new(&binary);
    cmd.arg("serve")
        .arg("--port")
        .arg(port.to_string())
        .arg("--model")
        .arg(&spec.model)
        .arg("--model-dir")
        .arg(&spec.model_dir)
        .arg("--mmproj")
        .arg(&spec.mmproj)
        .arg("--draft-model")
        .arg(&spec.draft_model)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(log_err))
        .env("PATH", enriched_path())
        .env("SPLASH_PORT", port.to_string());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| SplashError::Message(format!("spawn `{binary}`: {e}")))?;
    let pid = child.id();
    *MANAGED_PID.lock() = Some(pid);
    let _ = fs::write(PID_FILE, pid.to_string());

    // Reap in background so the tray/CLI process does not leave zombies.
    thread::spawn(move || {
        let _ = child.wait();
    });

    let deadline = Instant::now() + READY_TIMEOUT;
    loop {
        if Instant::now() > deadline {
            let tail = read_log_tail(&log_path, 40);
            let _ = stop(tool);
            return Err(SplashError::Message(format!(
                "Splash Ready timeout for {} (log {log_path}).\n{tail}",
                spec.model
            )));
        }

        if !pid_alive(pid) && current_model(port).as_deref() != Some(spec.model.as_str()) {
            // Process may have re-exec'd to splash serve-native under a new PID;
            // only fail if the HTTP endpoint never shows the model and our PID is gone
            // without another splash process.
            thread::sleep(POLL_INTERVAL);
            if current_model(port).as_deref() == Some(spec.model.as_str()) {
                return Ok(format!("Splash Ready ({})", spec.model));
            }
            if find_splash_pids().unwrap_or_default().is_empty() {
                let tail = read_log_tail(&log_path, 40);
                return Err(SplashError::Message(format!(
                    "Splash process exited before Ready (log {log_path}).\n{tail}"
                )));
            }
        }

        if current_model(port).as_deref() == Some(spec.model.as_str()) {
            return Ok(format!("Splash Ready ({})", spec.model));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

pub fn stop(tool: &Tool) -> Result<(), SplashError> {
    let port = port_of(tool);
    let mut pids = find_splash_pids().unwrap_or_default();
    if let Some(pid) = MANAGED_PID.lock().take() {
        pids.push(pid);
    }
    if let Ok(raw) = fs::read_to_string(PID_FILE) {
        if let Ok(pid) = raw.trim().parse::<u32>() {
            pids.push(pid);
        }
    }
    pids.sort_unstable();
    pids.dedup();

    for pid in &pids {
        let _ = signal_pid(*pid, false);
    }

    for _ in 0..20 {
        if current_model(port).is_none() && !http_up(port) {
            break;
        }
        thread::sleep(Duration::from_millis(500));
    }

    let remaining = find_splash_pids().unwrap_or_default();
    for pid in remaining {
        let _ = signal_pid(pid, true);
    }
    thread::sleep(Duration::from_millis(500));

    let _ = fs::remove_file(PID_FILE);
    *MANAGED_PID.lock() = None;

    if http_up(port) {
        return Err(SplashError::Message(
            "Splash still responding after stop attempts".into(),
        ));
    }
    Ok(())
}

fn resolve_splash_binary(tool: &Tool) -> Result<String, SplashError> {
    let name = tool.binary.as_deref().unwrap_or("splash");
    if Path::new(name).is_file() {
        return Ok(name.to_string());
    }
    for dir in enriched_path().split(':') {
        let candidate = PathBuf::from(dir).join(name);
        if candidate.is_file() {
            return Ok(candidate.to_string_lossy().into_owned());
        }
    }
    Err(SplashError::Message(format!(
        "找不到 `{name}`，请确认已安装并在 PATH 中（含 /opt/homebrew/bin）"
    )))
}

fn current_model(port: u16) -> Option<String> {
    let body = http_get_noproxy(
        &format!("http://127.0.0.1:{port}/v1/models"),
        Duration::from_secs(2),
    )
    .ok()?;
    extract_model_id(&body)
}

fn http_up(port: u16) -> bool {
    http_get_noproxy(
        &format!("http://127.0.0.1:{port}/v1/models"),
        Duration::from_secs(1),
    )
    .is_ok()
}

/// Direct TCP HTTP GET to loopback — never uses an HTTP proxy.
fn http_get_noproxy(url: &str, timeout: Duration) -> Result<String, String> {
    let url = url.strip_prefix("http://").ok_or("only http supported")?;
    let (hostport, path) = match url.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (url, "/".to_string()),
    };
    let addr = hostport
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or_else(|| format!("resolve failed: {hostport}"))?;

    let mut stream =
        TcpStream::connect_timeout(&addr, timeout).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;

    let host = hostport;
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| e.to_string())?;

    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf);
    let (header, body) = text.split_once("\r\n\r\n").ok_or("bad http response")?;
    let status = header.lines().next().unwrap_or("");
    if !status.contains("200") {
        return Err(format!("http status: {status}"));
    }
    Ok(body.trim().to_string())
}

fn extract_model_id(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.get("data")?
        .as_array()?
        .first()?
        .get("id")?
        .as_str()
        .map(|s| s.to_string())
}

fn extract_context_length(body: &str) -> Option<u64> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let first = v.get("data")?.as_array()?.first()?;
    first
        .get("context_length")
        .or_else(|| first.get("max_model_len"))
        .and_then(|x| x.as_u64())
}

fn find_splash_pids() -> Result<Vec<u32>, String> {
    // Match splash server process names used by the Homebrew splash package.
    let output = Command::new("pgrep")
        .args([
            "-f",
            r"splash serve|splash serve-native|server\.server.*--model local/qwen",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() && output.stdout.is_empty() {
        return Ok(vec![]);
    }
    let mut pids = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        if let Ok(pid) = line.trim().parse::<u32>() {
            // Skip ourselves if somehow matched.
            if pid != std::process::id() {
                pids.push(pid);
            }
        }
    }
    Ok(pids)
}

fn signal_pid(pid: u32, kill: bool) -> Result<(), String> {
    let sig = if kill { "-9" } else { "-TERM" };
    let status = Command::new("kill")
        .args([sig, &pid.to_string()])
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() || !pid_alive(pid) {
        Ok(())
    } else {
        Err(format!("kill {pid} failed"))
    }
}

fn pid_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn read_log_tail(path: &str, lines: usize) -> String {
    let Ok(content) = fs::read_to_string(path) else {
        return String::new();
    };
    let all: Vec<&str> = content.lines().collect();
    let start = all.len().saturating_sub(lines);
    all[start..].join("\n")
}

fn enriched_path() -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        parts.push(format!("{}/.local/bin", home.to_string_lossy()));
        parts.push(format!("{}/.cargo/bin", home.to_string_lossy()));
    }
    parts.push("/opt/homebrew/bin".into());
    parts.push("/usr/local/bin".into());
    if let Ok(path) = std::env::var("PATH") {
        parts.push(path);
    }
    parts.join(":")
}

fn chrono_like_now() -> String {
    // Avoid extra chrono dep: local-ish timestamp via system.
    Command::new("date")
        .arg("+%Y-%m-%d %H:%M:%S")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "now".into())
}

use std::net::ToSocketAddrs;
