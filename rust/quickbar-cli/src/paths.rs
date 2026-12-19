use std::env;
use std::path::PathBuf;

pub fn resolve_data_dir() -> PathBuf {
    if let Ok(p) = env::var("QUICKBAR_DATA") {
        let path = PathBuf::from(p);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    #[cfg(test)]
    {
        return std::env::temp_dir().join(format!("qb-cli-test-data-{}", std::process::id()));
    }
    #[cfg(not(test))]
    {
        resolve_data_dir_from_home()
    }
}

#[cfg(not(test))]
fn resolve_data_dir_from_home() -> PathBuf {
    let home = env::var_os("HOME").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    if let Some(home) = &home {
        let support = home.join("Library/Application Support");
        // Prefer the current dir; fall back to the legacy `.app` one so the CLI
        // keeps working before the daemon migrates it.
        let current = support.join("com.quickbar.desktop");
        let legacy = support.join("com.quickbar.app");
        return if current.exists() || !legacy.exists() { current } else { legacy };
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(ad) = env::var("APPDATA") {
            return PathBuf::from(ad).join("com.quickbar.desktop");
        }
    }
    if let Some(home) = home {
        return home.join(".quickbar");
    }
    PathBuf::from(".quickbar")
}

pub fn runtime_path() -> PathBuf {
    resolve_data_dir().join("runtime.json")
}

/// Home extension tools dir for offline guide display (mirrors daemon `resolve_home_tools_dir`).
pub fn resolve_home_tools_dir() -> PathBuf {
    if let Ok(p) = env::var("QUICKBAR_USER_TOOLS") {
        let path = PathBuf::from(p.trim());
        if !path.as_os_str().is_empty() {
            return expand_tilde(&path);
        }
    }
    if let Some(home) = env::var_os("HOME") {
        return PathBuf::from(home).join(".quickbar").join("tools");
    }
    PathBuf::from(".quickbar").join("tools")
}

fn expand_tilde(path: &PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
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
    path.clone()
}
