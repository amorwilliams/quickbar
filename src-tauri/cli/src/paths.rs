use std::env;
use std::path::PathBuf;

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

pub fn runtime_path() -> PathBuf {
    resolve_data_dir().join("runtime.json")
}
