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

/// Connect if a healthy daemon is already running (does not spawn).
pub fn try_daemon() -> Option<ApiClient> {
    try_connect(Duration::from_millis(400))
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
        // Prefer Swift app / headless daemon / legacy tray binary.
        for name in ["Quickbar", "Quickbar.app", "quickbar-daemon", "quickbar-app"] {
            let cand = dir.join(name);
            if cand.exists() {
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
            "../release/quickbar-daemon",
            "../debug/quickbar-daemon",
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
        "could not locate Quickbar.app / quickbar-daemon / quickbar-app (set QUICKBAR_APP)".into(),
    ))
}

fn spawn_daemon(app: &Path) -> Result<(), ApiError> {
    let _ = fs::create_dir_all(resolve_data_dir());

    // Prefer the Mach-O inside the .app with setsid: inherits QUICKBAR_* and
    // the caller's disk/volume access (LaunchServices `open -g` often stalls
    // on external volumes). New session so shell/session cleanup cannot take
    // the daemon (or its Splash children) with it.
    let exe = if app.extension().and_then(|e| e.to_str()) == Some("app") {
        let macos = app.join("Contents/MacOS");
        ["Quickbar", "quickbar-daemon", "quickbar-app"]
            .iter()
            .map(|n| macos.join(n))
            .find(|p| p.is_file())
            .unwrap_or_else(|| app.to_path_buf())
    } else {
        app.to_path_buf()
    };

    if exe.is_file() {
        let mut cmd = Command::new(&exe);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            unsafe {
                cmd.pre_exec(|| {
                    let _ = libc::setsid();
                    Ok(())
                });
            }
        }
        cmd.spawn()
            .map_err(|e| ApiError::Message(format!("spawn {}: {e}", exe.display())))?;
        eprintln!(
            "quickbar-cli: spawned {} with setsid (detached from CLI session)",
            exe.display()
        );
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        if app.extension().and_then(|e| e.to_str()) == Some("app") {
            let mut cmd = Command::new("open");
            cmd.args(["-g", "-a"]).arg(app);
            for key in [
                "QUICKBAR_TOOLS",
                "QUICKBAR_USER_TOOLS",
                "QUICKBAR_DATA",
                "QUICKBAR_APP",
            ] {
                if let Ok(val) = std::env::var(key) {
                    if !val.is_empty() {
                        cmd.arg("--env").arg(format!("{key}={val}"));
                    }
                }
            }
            let status = cmd
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|e| ApiError::Message(format!("open {}: {e}", app.display())))?;
            if status.success() {
                eprintln!(
                    "quickbar-cli: launched {} via open -g --env (fallback)",
                    app.display()
                );
                return Ok(());
            }
            return Err(ApiError::Message(format!(
                "open -g failed for {}",
                app.display()
            )));
        }
    }

    Err(ApiError::Message(format!(
        "could not spawn daemon from {}",
        app.display()
    )))
}
