//! Login-item / LaunchAgent autostart (shared by panel + CLI).
//!
//! Uses the `auto-launch` crate (same stack as tauri-plugin-autostart).
//! Default stays **disabled**; callers must explicitly enable.
//!
//! App path resolution (CLI / daemon):
//! 1. `QUICKBAR_APP` env (path to `.app` bundle or binary)
//! 2. If exe is inside `Quickbar.app/Contents/MacOS/`, return the `.app` bundle
//! 3. Sibling `Quickbar` / `Quickbar.app` / `quickbar-daemon` / `quickbar-app`
//! 4. `/Applications/Quickbar.app` (macOS)
//! 5. Current executable (when running as the tray app)

use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use std::env;
use std::path::{Path, PathBuf};

const APP_NAME: &str = "Quickbar";

#[derive(Debug, thiserror::Error)]
pub enum AutostartError {
    #[error("{0}")]
    Message(String),
}

fn builder_for(app_path: &Path) -> Result<AutoLaunch, AutostartError> {
    let path = app_path
        .canonicalize()
        .unwrap_or_else(|_| app_path.to_path_buf());
    let path_str = path.to_string_lossy().to_string();

    let mut b = AutoLaunchBuilder::new();
    b.set_app_name(APP_NAME);
    b.set_app_path(&path_str);
    #[cfg(target_os = "macos")]
    {
        // LaunchAgent plist under ~/Library/LaunchAgents — preferred over AppleScript.
        b.set_use_launch_agent(true);
    }
    b.build()
        .map_err(|e| AutostartError::Message(format!("autostart build: {e}")))
}

fn bundle_from_macos_dir(dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        if dir.ends_with("Contents/MacOS") {
            if let Some(bundle) = dir.parent().and_then(|p| p.parent()) {
                if bundle.extension().and_then(|e| e.to_str()) == Some("app") {
                    return Some(bundle.to_path_buf());
                }
            }
        }
    }
    let _ = dir;
    None
}

/// Resolve which binary/bundle should be registered for login start.
pub fn resolve_app_path() -> Result<PathBuf, AutostartError> {
    if let Ok(p) = env::var("QUICKBAR_APP") {
        let path = PathBuf::from(p);
        if path.exists() {
            return Ok(path);
        }
        return Err(AutostartError::Message(format!(
            "QUICKBAR_APP not found: {}",
            path.display()
        )));
    }

    let exe = env::current_exe()
        .map_err(|e| AutostartError::Message(format!("current_exe: {e}")))?;

    if let Some(dir) = exe.parent() {
        if let Some(bundle) = bundle_from_macos_dir(dir) {
            return Ok(bundle);
        }

        // Prefer the Swift app / daemon / legacy tray when the CLI is invoking.
        for name in ["Quickbar", "Quickbar.app", "quickbar-daemon", "quickbar-app"] {
            let sibling = dir.join(name);
            if sibling.exists() {
                return Ok(sibling);
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let apps = PathBuf::from("/Applications/Quickbar.app");
        if apps.exists() {
            return Ok(apps);
        }
    }

    Ok(exe)
}

pub fn is_enabled() -> Result<bool, AutostartError> {
    let path = resolve_app_path()?;
    let al = builder_for(&path)?;
    al.is_enabled()
        .map_err(|e| AutostartError::Message(format!("autostart is_enabled: {e}")))
}

pub fn enable() -> Result<(), AutostartError> {
    let path = resolve_app_path()?;
    let al = builder_for(&path)?;
    al.enable()
        .map_err(|e| AutostartError::Message(format!("autostart enable: {e}")))
}

pub fn disable() -> Result<(), AutostartError> {
    let path = resolve_app_path()?;
    let al = builder_for(&path)?;
    al.disable()
        .map_err(|e| AutostartError::Message(format!("autostart disable: {e}")))
}

pub fn status_report() -> Result<AutostartStatus, AutostartError> {
    let path = resolve_app_path()?;
    let enabled = is_enabled()?;
    Ok(AutostartStatus {
        enabled,
        app_path: path.to_string_lossy().to_string(),
        app_name: APP_NAME.into(),
    })
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AutostartStatus {
    pub enabled: bool,
    pub app_path: String,
    pub app_name: String,
}
