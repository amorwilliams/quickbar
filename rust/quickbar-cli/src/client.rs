use crate::paths::runtime_path;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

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

/// Why the daemon could not be reached.
///
/// The CLI never launches the tray app: a daemon spawned from an agent's shell
/// inherits that shell's sandbox (no TCC, no external-volume access) and is
/// worse than none. Callers get a precise reason instead of a hidden spawn.
pub enum ProbeFailure {
    /// Runtime file missing / stale pid / socket gone: the app is just not running.
    NotRunning { runtime: PathBuf },
    /// Socket rejected the connection (sandbox EPERM). Spawning cannot fix it.
    SandboxBlocked { socket: String, error: String },
    /// Something is listening but not answering like a Quickbar daemon.
    Unresponsive { socket: String, error: String },
}

impl ProbeFailure {
    pub fn message(&self) -> String {
        match self {
            ProbeFailure::NotRunning { runtime } => format!(
                "Quickbar daemon is not running (no healthy runtime at {}).\nStart Quickbar.app (⌘⇧Space) or run `quickbar-daemon` first; the CLI never launches it for you.",
                runtime.display()
            ),
            ProbeFailure::SandboxBlocked { socket, error } => format!(
                "Quickbar daemon socket {} is blocked by the calling environment ({error}).\nThis usually means the caller runs sandboxed (agent/CLI sandbox without socket access); launching the app from here would not help, so start Quickbar.app from your own session instead.",
                socket
            ),
            ProbeFailure::Unresponsive { socket, error } => format!(
                "Quickbar daemon at {} did not answer ({error}). Is the tray app stuck? Restart Quickbar.app.",
                socket
            ),
        }
    }
}

/// Connect to the running daemon, or explain why we cannot.
pub fn ensure_daemon() -> Result<ApiClient, ApiError> {
    match probe(Duration::from_millis(400)) {
        Ok(client) => Ok(client),
        Err(failure) => Err(ApiError::Message(failure.message())),
    }
}

/// Connect if a healthy daemon is already running (never spawns).
pub fn try_daemon() -> Option<ApiClient> {
    probe(Duration::from_millis(400)).ok()
}

fn probe(timeout: Duration) -> Result<ApiClient, ProbeFailure> {
    let runtime = runtime_path();
    let info = match read_runtime() {
        Some(info) => info,
        None => return Err(ProbeFailure::NotRunning { runtime }),
    };
    if !pid_alive(info.pid) {
        return Err(ProbeFailure::NotRunning { runtime });
    }
    let sock = Path::new(&info.socket);
    if !sock.exists() {
        return Err(ProbeFailure::NotRunning { runtime });
    }

    let client = ApiClient { info };
    match client.call_with_timeout("ping", json!({}), timeout.max(Duration::from_millis(200))) {
        Ok(_) => Ok(client),
        Err(ApiError::Message(msg)) => {
            let socket = client.info().socket.clone();
            if classify_connect_error(&msg) {
                Err(ProbeFailure::SandboxBlocked { socket, error: msg })
            } else {
                Err(ProbeFailure::Unresponsive { socket, error: msg })
            }
        }
    }
}

/// True when a connect failure looks like an environment (sandbox) block rather
/// than a stopped daemon: EPERM/EACCES from the socket, or another policy error.
fn classify_connect_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "operation not permitted",
        "permission denied",
        "denied by policy",
        "sandbox",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_errors_are_classified_as_blocked() {
        for msg in [
            "connect /tmp/q.sock: Operation not permitted (os error 1)",
            "connect /tmp/q.sock: Permission denied (os error 13)",
            "denied by policy",
        ] {
            assert!(classify_connect_error(msg), "{msg}");
        }
    }

    #[test]
    fn ordinary_connect_errors_are_not_sandbox_blocks() {
        for msg in [
            "connect /tmp/q.sock: Connection refused (os error 61)",
            "connect /tmp/q.sock: No such file or directory (os error 2)",
            "read: unexpected EOF",
        ] {
            assert!(!classify_connect_error(msg), "{msg}");
        }
    }

    #[test]
    fn missing_runtime_reports_not_running_without_spawning() {
        // Point the runtime at an empty temp dir: the CLI must fail fast with a
        // clear message and never try to launch the app (owner's rule: a daemon
        // started from a sandboxed caller is worse than none).
        let dir = std::env::temp_dir().join(format!("qb-cli-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("QUICKBAR_DATA", &dir);
        let started = std::time::Instant::now();
        let err = ensure_daemon().err().expect("expected an error");
        let elapsed = started.elapsed();
        std::env::remove_var("QUICKBAR_DATA");
        let _ = std::fs::remove_dir_all(&dir);

        let text = err.to_string();
        assert!(text.contains("not running"), "{text}");
        assert!(text.contains("never launches"), "{text}");
        assert!(elapsed < Duration::from_secs(3), "probe should fail fast, took {elapsed:?}");
    }
}
