//! Daemon runtime file: pid, port, token (mode 0600).
use crate::core::paths::{resolve_data_dir, runtime_path};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeInfo {
    pub pid: u32,
    pub port: u16,
    pub host: String,
    pub token: String,
    pub started_at: u64,
}

impl RuntimeInfo {
    pub fn base_url(&self) -> String {
        format!("http://{}:{}", self.host, self.port)
    }
}

pub fn generate_token() -> String {
    let mut buf = [0u8; 16];
    fill_random(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn fill_random(buf: &mut [u8]) {
    #[cfg(unix)]
    {
        if let Ok(mut f) = fs::File::open("/dev/urandom") {
            use std::io::Read;
            if f.read_exact(buf).is_ok() {
                return;
            }
        }
    }
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    let mut n = t ^ (pid << 32) ^ (pid << 64);
    for b in buf.iter_mut() {
        n = n.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(1);
        *b = (n >> 56) as u8;
    }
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
        "quickbar: wrote runtime {} (port {})",
        path.display(),
        info.port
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

/// Remove runtime.json only if it was written by this process.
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

/// True when runtime file points at a live process that answers /health with our token.
pub fn daemon_reachable(timeout_ms: u64) -> Option<RuntimeInfo> {
    let info = read_runtime()?;
    if !pid_alive(info.pid) {
        return None;
    }
    let url = format!("{}/health", info.base_url());
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_millis(timeout_ms))
        .build();
    let ok = agent
        .get(&url)
        .set("X-Quickbar-Token", &info.token)
        .call()
        .ok()
        .map(|r| r.status() == 200)
        .unwrap_or(false);
    if ok {
        Some(info)
    } else {
        None
    }
}

#[cfg(test)]
mod rt_tests {
    use super::*;

    #[test]
    fn write_and_read_runtime() {
        let dir = std::env::temp_dir().join(format!("qb-rt-test-{}", std::process::id()));
        std::env::set_var("QUICKBAR_DATA", &dir);
        let info = RuntimeInfo {
            pid: 1,
            port: 9,
            host: "127.0.0.1".into(),
            token: "abc".into(),
            started_at: 0,
        };
        let p = write_runtime(&info).unwrap();
        assert!(p.exists(), "missing {}", p.display());
        let got = read_runtime().unwrap();
        assert_eq!(got.token, "abc");
        clear_runtime();
        let _ = std::fs::remove_dir_all(dir);
    }
}
