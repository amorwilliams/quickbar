use crate::paths::{resolve_data_dir, runtime_path};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeInfo {
    pub pid: u32,
    pub socket: String,
    #[serde(default)]
    pub started_at: u64,
}

#[derive(Debug)]
pub enum ApiError {
    Message(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Message(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for ApiError {}

pub struct ApiClient {
    info: RuntimeInfo,
}

impl ApiClient {
    pub fn info(&self) -> &RuntimeInfo {
        &self.info
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value, ApiError> {
        // Splash start/switch can take minutes.
        self.call_with_timeout(method, params, Duration::from_secs(300))
    }

    fn call_with_timeout(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, ApiError> {
        let path = PathBuf::from(&self.info.socket);
        let stream = UnixStream::connect(&path).map_err(|e| {
            ApiError::Message(format!("connect {}: {e}", path.display()))
        })?;
        stream
            .set_read_timeout(Some(timeout))
            .map_err(|e| ApiError::Message(e.to_string()))?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| ApiError::Message(e.to_string()))?;

        let req = json!({ "method": method, "params": params });
        let mut buf = serde_json::to_vec(&req).map_err(|e| ApiError::Message(e.to_string()))?;
        buf.push(b'\n');

        let mut stream = stream;
        stream
            .write_all(&buf)
            .map_err(|e| ApiError::Message(format!("write: {e}")))?;
        stream
            .flush()
            .map_err(|e| ApiError::Message(format!("flush: {e}")))?;

        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| ApiError::Message(format!("read: {e}")))?;
        if line.trim().is_empty() {
            return Err(ApiError::Message("empty response from daemon".into()));
        }
        let v: Value = serde_json::from_str(line.trim())
            .map_err(|e| ApiError::Message(format!("bad JSON from daemon: {e}")))?;
        if v.get("ok") == Some(&Value::Bool(false)) {
            let err = v
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("unknown error");
            return Err(ApiError::Message(err.into()));
        }
        Ok(v.get("result").cloned().unwrap_or(Value::Null))
    }
}

pub fn ensure_daemon(allow_spawn: bool) -> Result<ApiClient, ApiError> {
    if let Some(client) = try_connect(Duration::from_millis(400)) {
        return Ok(client);
    }
    if !allow_spawn {
        return Err(ApiError::Message(format!(
            "Quickbar daemon not running (no healthy runtime at {}). Start Quickbar.app or quickbar-app first.",
            runtime_path().display()
        )));
    }
    let app = resolve_app_binary()?;
    spawn_daemon(&app)?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if let Some(client) = try_connect(Duration::from_millis(300)) {
            return Ok(client);
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err(ApiError::Message(format!(
        "started {} but daemon IPC did not become ready within 8s (expected {}). Is the tray app stuck?",
        app.display(),
        runtime_path().display()
    )))
}

fn try_connect(timeout: Duration) -> Option<ApiClient> {
    let info = read_runtime()?;
    if !pid_alive(info.pid) {
        return None;
    }
    let sock = Path::new(&info.socket);
    if !sock.exists() {
        return None;
    }
    let client = ApiClient { info };
    match client.call_with_timeout("ping", json!({}), timeout.max(Duration::from_millis(200))) {
        Ok(_) => Some(client),
        Err(_) => None,
    }
}

fn read_runtime() -> Option<RuntimeInfo> {
    let raw = fs::read_to_string(runtime_path()).ok()?;
    serde_json::from_str(&raw).ok()
}

fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

fn resolve_app_binary() -> Result<PathBuf, ApiError> {
    if let Ok(p) = std::env::var("QUICKBAR_APP") {
        let path = PathBuf::from(p);
        if path.exists() {
            return Ok(path);
        }
        return Err(ApiError::Message(format!(
            "QUICKBAR_APP not found: {}",
            path.display()
        )));
    }

    let exe = std::env::current_exe().map_err(|e| ApiError::Message(e.to_string()))?;
    if let Some(dir) = exe.parent() {
        for name in ["quickbar-app", "Quickbar"] {
            let cand = dir.join(name);
            if cand.is_file() {
                return Ok(cand);
            }
        }
        if dir.ends_with("Contents/MacOS") {
            if let Some(bundle) = dir.parent().and_then(|p| p.parent()) {
                if bundle.extension().and_then(|e| e.to_str()) == Some("app") {
                    return Ok(bundle.to_path_buf());
                }
            }
        }
        for rel in [
            "../release/quickbar-app",
            "../debug/quickbar-app",
            "bundle/macos/Quickbar.app",
            "../bundle/macos/Quickbar.app",
        ] {
            let cand = dir.join(rel);
            if cand.exists() {
                return Ok(cand);
            }
        }
    }

    let apps = PathBuf::from("/Applications/Quickbar.app");
    if apps.exists() {
        return Ok(apps);
    }

    Err(ApiError::Message(
        "could not locate quickbar-app / Quickbar.app (set QUICKBAR_APP)".into(),
    ))
}

fn spawn_daemon(app: &Path) -> Result<(), ApiError> {
    let _ = fs::create_dir_all(resolve_data_dir());

    // Prefer the Mach-O inside the .app so QUICKBAR_* env is inherited.
    // `open -g` drops the parent environment and can stall on volume access.
    let exe = if app.extension().and_then(|e| e.to_str()) == Some("app") {
        let macos = app.join("Contents/MacOS");
        ["quickbar-app", "Quickbar"]
            .iter()
            .map(|n| macos.join(n))
            .find(|p| p.is_file())
            .unwrap_or_else(|| app.to_path_buf())
    } else {
        app.to_path_buf()
    };

    if exe.extension().and_then(|e| e.to_str()) == Some("app") {
        #[cfg(target_os = "macos")]
        {
            let status = Command::new("open")
                .args(["-g", "-a"])
                .arg(&exe)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|e| ApiError::Message(format!("open {}: {e}", exe.display())))?;
            if !status.success() {
                return Err(ApiError::Message(format!(
                    "open -g failed for {}",
                    exe.display()
                )));
            }
            return Ok(());
        }
    }

    Command::new(&exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| ApiError::Message(format!("spawn {}: {e}", exe.display())))?;
    Ok(())
}
