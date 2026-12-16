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
pub(crate) async fn list_splash_models(
    state: State<'_, Arc<AppState>>,
    tool_id: Option<String>,
) -> Result<Vec<core::ModelListing>, String> {
    let daemon = state.daemon.clone();
    let id = tool_id.unwrap_or_else(|| "splash".into());
    blocking(move || daemon.list_models(&id)).await
}

#[tauri::command]
pub(crate) async fn get_splash_config(
    state: State<'_, Arc<AppState>>,
) -> Result<core::SplashConfigView, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.splash_config(None)).await
}

#[tauri::command]
pub(crate) async fn set_splash_config(
    state: State<'_, Arc<AppState>>,
    models_root: Option<String>,
    draft_root: Option<String>,
    clear_models_root: Option<bool>,
    clear_draft_root: Option<bool>,
) -> Result<core::SplashConfigView, String> {
    let daemon = state.daemon.clone();
    blocking(move || {
        if clear_models_root.unwrap_or(false) {
            daemon.config_unset("splash-models-root")?;
        } else if let Some(v) = models_root {
            daemon.config_set("splash-models-root", &v)?;
        }
        if clear_draft_root.unwrap_or(false) {
            daemon.config_unset("splash-draft-root")?;
        } else if let Some(v) = draft_root {
            daemon.config_set("splash-draft-root", &v)?;
        }
        daemon.splash_config(None)
    })
    .await
}

pub(crate) fn folder_path_from_dialog(app: &AppHandle, title: &str) -> Result<Option<String>, String> {
    #[cfg(desktop)]
    {
        let picked = app
            .dialog()
            .file()
            .set_title(title)
            .blocking_pick_folder();
        let Some(file_path) = picked else {
            return Ok(None);
        };
        let path = file_path
            .into_path()
            .map_err(|e| format!("invalid folder path: {e}"))?;
        Ok(Some(path.to_string_lossy().into_owned()))
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, title);
        Err("folder picker unsupported".into())
    }
}

pub(crate) fn after_models_path_change(daemon: &Daemon) -> (Option<usize>, Option<String>) {
    match daemon.list_models("splash") {
        Ok(m) => (Some(m.len()), None),
        Err(e) => (Some(0), Some(e)),
    }
}

#[tauri::command]
pub(crate) fn pick_splash_models_dir(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<DirPickResult, String> {
    let Some(path) = folder_path_from_dialog(&app, "选择 Splash 模型目录")? else {
        return Ok(DirPickResult {
            cancelled: true,
            config: None,
            models_count: None,
            models_error: None,
            path: None,
        });
    };
    let config = state.daemon.config_set("splash-models-root", &path)?;
    let (models_count, models_error) = after_models_path_change(&state.daemon);
    let _ = app.emit("tools-changed", ());
    Ok(DirPickResult {
        cancelled: false,
        config: Some(config),
        models_count,
        models_error,
        path: Some(path),
    })
}

#[tauri::command]
pub(crate) fn pick_splash_draft_dir(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<DirPickResult, String> {
    let Some(path) = folder_path_from_dialog(&app, "选择 Splash Draft 目录")? else {
        return Ok(DirPickResult {
            cancelled: true,
            config: None,
            models_count: None,
            models_error: None,
            path: None,
        });
    };
    let config = state.daemon.config_set("splash-draft-root", &path)?;
    let (models_count, models_error) = after_models_path_change(&state.daemon);
    let _ = app.emit("tools-changed", ());
    Ok(DirPickResult {
        cancelled: false,
        config: Some(config),
        models_count,
        models_error,
        path: Some(path),
    })
}

#[tauri::command]
pub(crate) fn clear_splash_draft_dir(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<DirPickResult, String> {
    let config = state.daemon.config_unset("splash-draft-root")?;
    let (models_count, models_error) = after_models_path_change(&state.daemon);
    let _ = app.emit("tools-changed", ());
    Ok(DirPickResult {
        cancelled: false,
        config: Some(config),
        models_count,
        models_error,
        path: None,
    })
}

#[tauri::command]
pub(crate) fn clear_splash_models_dir(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<DirPickResult, String> {
    let config = state.daemon.config_unset("splash-models-root")?;
    let (models_count, models_error) = after_models_path_change(&state.daemon);
    let _ = app.emit("tools-changed", ());
    Ok(DirPickResult {
        cancelled: false,
        config: Some(config),
        models_count,
        models_error,
        path: None,
    })
}
