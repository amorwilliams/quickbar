//! Tauri command handlers (split by domain; signatures unchanged).
#![allow(unused_imports)]
use crate::core;
use crate::{blocking, AppState, GlobalShortcutStatus, UpdateCheckResult, DirPickResult};
use crate::core::{ActionResult, AutostartStatus, Daemon, Prefs, ToolRuntimeStatus, ToolScore, ToolView, DEFAULT_CREATOR_SHORTCUT, DEFAULT_GLOBAL_SHORTCUT};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State, Emitter, LogicalSize, WebviewWindow};
#[cfg(desktop)]
use tauri_plugin_dialog::DialogExt;
#[cfg(desktop)]
use tauri_plugin_updater::UpdaterExt;


#[tauri::command]
pub(crate) async fn get_audit_tail(
    state: State<'_, Arc<AppState>>,
    limit: Option<usize>,
) -> Result<Vec<serde_json::Value>, String> {
    let daemon = state.daemon.clone();
    let limit = limit.unwrap_or(40);
    blocking(move || daemon.audit_tail(limit)).await
}

#[tauri::command]
pub(crate) async fn search_history(
    state: State<'_, Arc<AppState>>,
    query: Option<String>,
    limit: Option<usize>,
    since_ts: Option<u64>,
) -> Result<core::HistorySearchResult, String> {
    let daemon = state.daemon.clone();
    let query = query.unwrap_or_default();
    blocking(move || daemon.search_history(&query, limit, since_ts)).await
}

#[tauri::command]
pub(crate) fn open_audit_log() -> Result<String, String> {
    let path = core::audit::audit_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if !path.exists() {
        std::fs::write(&path, "").map_err(|e| e.to_string())?;
    }
    open::that(&path).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn open_daemon_log() -> Result<String, String> {
    let path = core::logging::daemon_log_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if !path.exists() {
        std::fs::write(&path, "").map_err(|e| e.to_string())?;
    }
    open::that(&path).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) async fn reset_prefs(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.reset_prefs()).await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExportDiagnosticsResult {
    cancelled: bool,
    path: Option<String>,
}

#[tauri::command]
pub(crate) fn export_diagnostics(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<ExportDiagnosticsResult, String> {
    let version = app.package_info().version.to_string();
    let body = state.daemon.diagnostics_text(&version);
    let stamp = std::process::Command::new("date")
        .arg("+%Y%m%d-%H%M%S")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "now".into());
    let default_name = format!("quickbar-diagnostics-{stamp}.txt");

    #[cfg(desktop)]
    {
        let picked = app
            .dialog()
            .file()
            .set_file_name(&default_name)
            .add_filter("Text", &["txt"])
            .blocking_save_file();
        let Some(file_path) = picked else {
            return Ok(ExportDiagnosticsResult {
                cancelled: true,
                path: None,
            });
        };
        let path = file_path
            .into_path()
            .map_err(|e| format!("invalid save path: {e}"))?;
        std::fs::write(&path, body).map_err(|e| format!("write {}: {e}", path.display()))?;
        Ok(ExportDiagnosticsResult {
            cancelled: false,
            path: Some(path.to_string_lossy().into_owned()),
        })
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, body, default_name);
        Err("export unsupported".into())
    }
}

#[tauri::command]
pub(crate) fn open_data_dir(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    let dir = state.daemon.prefs_info().data_dir;
    open::that(&dir).map_err(|e| format!("open {dir}: {e}"))?;
    Ok(dir)
}
