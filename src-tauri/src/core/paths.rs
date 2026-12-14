use std::env;
use std::path::{Path, PathBuf};

/// Resolve application data directory for preferences / usage stats.
/// Priority: `QUICKBAR_DATA` → macOS Application Support → `~/.quickbar` → `./.quickbar`.
pub fn resolve_data_dir() -> PathBuf {
    if let Ok(p) = env::var("QUICKBAR_DATA") {
        let path = PathBuf::from(p);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }

    let home = env::var_os("HOME").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    if let Some(home) = &home {
        return home.join("Library/Application Support/com.quickbar.app");
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(ad) = env::var("APPDATA") {
            return PathBuf::from(ad).join("com.quickbar.app");
        }
    }
    if let Some(home) = home {
        return home.join(".quickbar");
    }
    PathBuf::from(".quickbar")
}

pub fn prefs_path() -> PathBuf {
    resolve_data_dir().join("preferences.json")
}

pub fn runtime_path() -> PathBuf {
    resolve_data_dir().join("runtime.json")
}

/// Unix domain socket path for CLI ↔ daemon IPC.
pub fn socket_path() -> PathBuf {
    resolve_data_dir().join("quickbar.sock")
}

/// Resolve the tools directory.
/// Priority: QUICKBAR_TOOLS env → cwd/tools → next to executable → cargo manifest ../tools → resource dir.
pub fn resolve_tools_dir() -> PathBuf {
    if let Ok(p) = env::var("QUICKBAR_TOOLS") {
        let path = PathBuf::from(p);
        if path.is_dir() {
            return path;
        }
    }

    if let Ok(cwd) = env::current_dir() {
        let candidate = cwd.join("tools");
        if candidate.is_dir() {
            return candidate;
        }
        // When running from src-tauri/
        let candidate = cwd.join("../tools");
        if candidate.is_dir() {
            return candidate.canonicalize().unwrap_or(candidate);
        }
    }

    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("tools"),
                dir.join("../tools"),
                dir.join("../../tools"),
                dir.join("../../../tools"),
                dir.join("../Resources/tools"),
            ] {
                if candidate.is_dir() {
                    return candidate.canonicalize().unwrap_or(candidate);
                }
            }
        }
    }

    // Dev: Cargo.toml lives in src-tauri/
    let manifest_tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools");
    if manifest_tools.is_dir() {
        return manifest_tools.canonicalize().unwrap_or(manifest_tools);
    }

    PathBuf::from("tools")
}
