use crate::paths::{resolve_data_dir, runtime_path};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeInfo {
    pub pid: u32,
    pub port: u16,
    pub host: String,
    pub token: String,
    #[serde(default)]
    pub started_at: u64,
}

impl RuntimeInfo {
    pub fn base_url(&self) -> String {
        format!("http://{}:{}", self.host, self.port)
    }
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
    agent: ureq::Agent,
}

impl ApiClient {
    pub fn info(&self) -> &RuntimeInfo {
        &self.info
    }

    pub fn get(&self, path: &str) -> Result<Value, ApiError> {
        self.request("GET", path, None)
    }

    pub fn post(&self, path: &str, body: &Value) -> Result<Value, ApiError> {
        self.request("POST", path, Some(body))
    }

    fn request(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, ApiError> {
        let url = format!("{}{path}", self.info.base_url());
        let mut req = match method {
            "GET" => self.agent.get(&url),
            "POST" => self.agent.post(&url),
            _ => return Err(ApiError::Message(format!("unsupported method {method}"))),
        };
        req = req.set("X-Quickbar-Token", &self.info.token);
        let result = if let Some(b) = body {
            req.send_json(b.clone())
        } else {
            req.call()
        };
        match result {
            Ok(resp) => {
                let text = resp.into_string().map_err(|e| ApiError::Message(e.to_string()))?;
                if text.trim().is_empty() {
                    return Ok(Value::Null);
                }
                let v: Value = serde_json::from_str(&text)
                    .map_err(|e| ApiError::Message(format!("bad JSON from daemon: {e}")))?;
                if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
                    if v.get("ok") == Some(&Value::Bool(false)) {
                        return Err(ApiError::Message(err.into()));
                    }
                }
                Ok(v)
            }
            Err(ureq::Error::Status(code, resp)) => {
                let text = resp.into_string().unwrap_or_default();
                let msg = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| {
                        v.get("error")
                            .and_then(|e| e.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or(text);
                Err(ApiError::Message(format!("HTTP {code}: {msg}")))
            }
            Err(e) => Err(ApiError::Message(format!("request failed: {e}"))),
        }
    }
}

pub fn ensure_daemon(allow_spawn: bool) -> Result<ApiClient, ApiError> {
    if let Some(client) = try_connect(400) {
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
        if let Some(client) = try_connect(300) {
            return Ok(client);
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err(ApiError::Message(format!(
        "started {} but daemon API did not become ready within 8s (expected {}). Is the tray app stuck?",
        app.display(),
        runtime_path().display()
    )))
}

fn try_connect(timeout_ms: u64) -> Option<ApiClient> {
    let info = read_runtime()?;
    if !pid_alive(info.pid) {
        return None;
    }
    let probe = ureq::AgentBuilder::new()
        .timeout(Duration::from_millis(timeout_ms.max(2000)))
        .build();
    let url = format!("{}/health", info.base_url());
    let ok = probe
        .get(&url)
        .set("X-Quickbar-Token", &info.token)
        .call()
        .ok()
        .map(|r| r.status() == 200)
        .unwrap_or(false);
    if !ok {
        return None;
    }
    // Splash start/switch can take minutes; keep client requests open long enough.
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(300))
        .build();
    Some(ApiClient { info, agent })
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
        // Inside .app/Contents/MacOS — prefer the bundle for `open -g`
        if dir.ends_with("Contents/MacOS") {
            if let Some(bundle) = dir.parent().and_then(|p| p.parent()) {
                if bundle.extension().and_then(|e| e.to_str()) == Some("app") {
                    return Ok(bundle.to_path_buf());
                }
            }
        }
        // Dev: sibling release/debug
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
    // Ensure data dir exists so runtime.json can appear.
    let _ = fs::create_dir_all(resolve_data_dir());

    #[cfg(target_os = "macos")]
    {
        if app.extension().and_then(|e| e.to_str()) == Some("app") {
            let status = Command::new("open")
                .args(["-g", "-a"])
                .arg(app)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|e| ApiError::Message(format!("open {}: {e}", app.display())))?;
            if !status.success() {
                return Err(ApiError::Message(format!(
                    "open -g failed for {}",
                    app.display()
                )));
            }
            return Ok(());
        }
    }

    Command::new(app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| ApiError::Message(format!("spawn {}: {e}", app.display())))?;
    Ok(())
}
