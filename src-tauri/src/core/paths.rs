use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const ENV_TOOLS: &str = "QUICKBAR_TOOLS";
pub const ENV_USER_TOOLS: &str = "QUICKBAR_USER_TOOLS";
pub const DEFAULT_USER_TOOLS_DISPLAY: &str = "~/.quickbar/tools";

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

fn expand_tilde(raw: &str) -> PathBuf {
    let s = raw.trim();
    if s == "~" {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home);
        }
    }
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(s)
}

/// Built-in / bundled tools directory (ignores `QUICKBAR_TOOLS`).
/// Priority: cwd/tools → next to executable → cargo manifest ../tools → `tools`.
pub fn resolve_builtin_tools_dir() -> PathBuf {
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

/// User extension tools directory: `QUICKBAR_USER_TOOLS` or `~/.quickbar/tools`.
pub fn resolve_user_tools_dir() -> PathBuf {
    if let Ok(p) = env::var(ENV_USER_TOOLS) {
        let path = expand_tilde(&p);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    if let Some(home) = env::var_os("HOME") {
        return PathBuf::from(home).join(".quickbar").join("tools");
    }
    PathBuf::from(".quickbar").join("tools")
}

/// Ensure the user tools directory exists (`mkdir -p`). Returns the path.
pub fn ensure_user_tools_dir() -> Result<PathBuf, String> {
    let dir = resolve_user_tools_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("创建用户工具目录失败 {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Layout of tool YAML sources.
#[derive(Debug, Clone)]
pub struct ToolsPaths {
    /// Directory used when `QUICKBAR_TOOLS` fully overrides loading.
    pub override_dir: Option<PathBuf>,
    pub builtin_dir: PathBuf,
    pub user_dir: PathBuf,
    pub user_dir_source: &'static str,
}

impl ToolsPaths {
    pub fn resolve() -> Self {
        let override_dir = env::var(ENV_TOOLS).ok().and_then(|p| {
            let path = expand_tilde(&p);
            if path.is_dir() {
                Some(path)
            } else {
                None
            }
        });
        let user_dir = resolve_user_tools_dir();
        let user_dir_source = if env::var_os(ENV_USER_TOOLS).is_some() {
            "env"
        } else {
            "default"
        };
        Self {
            override_dir,
            builtin_dir: resolve_builtin_tools_dir(),
            user_dir,
            user_dir_source,
        }
    }

    /// Directories that should be watched for YAML changes.
    pub fn watch_dirs(&self) -> Vec<PathBuf> {
        if let Some(o) = &self.override_dir {
            return vec![o.clone()];
        }
        let mut dirs = vec![self.builtin_dir.clone()];
        if self.user_dir.is_dir() {
            dirs.push(self.user_dir.clone());
        }
        dirs
    }

    /// Primary directory for legacy callers / icon fallback (builtin or override).
    pub fn primary_dir(&self) -> &Path {
        self.override_dir
            .as_deref()
            .unwrap_or(self.builtin_dir.as_path())
    }
}

/// Resolve the tools directory (legacy helper).
/// When `QUICKBAR_TOOLS` is set and exists, that directory; otherwise builtin tools dir.
pub fn resolve_tools_dir() -> PathBuf {
    ToolsPaths::resolve().primary_dir().to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn user_tools_default_under_home_quickbar() {
        let _g = ENV_LOCK.lock().unwrap();
        env::remove_var(ENV_USER_TOOLS);
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let dir = resolve_user_tools_dir();
        assert_eq!(dir, PathBuf::from(home).join(".quickbar").join("tools"));
    }

    #[test]
    fn user_tools_env_override_expands_tilde() {
        let _g = ENV_LOCK.lock().unwrap();
        let tmp = env::temp_dir().join(format!(
            "qb-user-tools-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        env::set_var(ENV_USER_TOOLS, &tmp);
        assert_eq!(resolve_user_tools_dir(), tmp);
        env::remove_var(ENV_USER_TOOLS);
        let _ = fs::remove_dir_all(&tmp);
    }
}
