//! Daemon runtime file: pid, socket path, started_at (mode 0600).
use crate::core::paths::{resolve_data_dir, runtime_path};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeInfo {
    pub pid: u32,
    pub socket: String,
    pub started_at: u64,
    /// Daemon binary version (`CARGO_PKG_VERSION`) when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

pub fn write_runtime(info: &RuntimeInfo) -> Result<PathBuf, String> {
    let dir = resolve_data_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("create data dir {}: {e}", dir.display()))?;
    let path = runtime_path();
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(info).map_err(|e| e.to_string())?;
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("write {}: {e}", tmp.display()))?;
        f.write_all(json.as_bytes())
            .map_err(|e| format!("write {}: {e}", tmp.display()))?;
        f.write_all(b"\n").map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
        }
    }
    fs::rename(&tmp, &path).map_err(|e| format!("rename runtime: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    eprintln!(
        "quickbar: wrote runtime {} (socket {})",
        path.display(),
        info.socket
    );
    Ok(path)
}

pub fn read_runtime() -> Option<RuntimeInfo> {
    let raw = fs::read_to_string(runtime_path()).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn clear_runtime() {
    let path = runtime_path();
    let _ = fs::remove_file(&path);
}

pub fn clear_socket_file(path: &Path) {
    let _ = fs::remove_file(path);
}

/// Remove runtime.json only if written by this process.
/// Socket unlink is owned by `IpcServer` Drop (must wake `accept` before unlink).
pub fn clear_runtime_if_ours() {
    if let Some(info) = read_runtime() {
        if info.pid == std::process::id() {
            eprintln!("quickbar: clearing our runtime.json (pid {})", info.pid);
            clear_runtime();
        }
    }
}

pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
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

/// True when runtime points at a live process that answers `ping` on the Unix socket.
pub fn daemon_reachable(timeout_ms: u64) -> Option<RuntimeInfo> {
    let info = read_runtime()?;
    if !pid_alive(info.pid) {
        return None;
    }
    let sock = PathBuf::from(&info.socket);
    if !sock.exists() {
        return None;
    }
    if ping_socket(&sock, Duration::from_millis(timeout_ms.max(50))).is_ok() {
        Some(info)
    } else {
        None
    }
}

pub fn ping_socket(path: &Path, timeout: Duration) -> Result<(), String> {
    let stream = UnixStream::connect(path).map_err(|e| format!("connect {}: {e}", path.display()))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    let mut stream = stream;
    stream
        .write_all(b"{\"method\":\"ping\",\"params\":{}}\n")
        .map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("read ping: {e}"))?;
    let v: serde_json::Value =
        serde_json::from_str(line.trim()).map_err(|e| format!("bad ping JSON: {e}"))?;
    if v.get("ok") == Some(&serde_json::Value::Bool(true)) {
        Ok(())
    } else {
        Err(format!("ping failed: {line}"))
    }
}

#[cfg(test)]
mod rt_tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;

    #[test]
    fn write_and_read_runtime() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("qb-rt-test-{}", std::process::id()));
        let prev = std::env::var_os("QUICKBAR_DATA");
        std::env::set_var("QUICKBAR_DATA", &dir);
        let info = RuntimeInfo {
            pid: 1,
            socket: dir.join("quickbar.sock").to_string_lossy().into(),
            started_at: 0,
            version: Some("0.0.0-test".into()),
        };
        let p = write_runtime(&info).unwrap();
        assert!(p.exists(), "missing {}", p.display());
        let got = read_runtime().unwrap();
        assert_eq!(got.socket, info.socket);
        clear_runtime();
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_DATA", v),
            None => std::env::remove_var("QUICKBAR_DATA"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
