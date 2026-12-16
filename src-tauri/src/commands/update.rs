//! Tauri command handlers (split by domain; signatures unchanged).
#![allow(unused_imports)]
use crate::core;
use crate::{blocking, AppState, GlobalShortcutStatus, UpdateCheckResult, DirPickResult};
use crate::core::{ActionResult, AutostartStatus, Daemon, Prefs, ToolRuntimeStatus, ToolScore, ToolView, DEFAULT_CREATOR_SHORTCUT, DEFAULT_GLOBAL_SHORTCUT};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager, State, Emitter, LogicalSize, WebviewWindow};
#[cfg(desktop)]
use tauri_plugin_dialog::DialogExt;
#[cfg(desktop)]
use tauri_plugin_updater::UpdaterExt;


#[tauri::command]
pub(crate) fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[cfg(desktop)]
#[tauri::command]
pub(crate) async fn check_update(app: AppHandle) -> Result<UpdateCheckResult, String> {
    let current_version = app.package_info().version.to_string();
    let updater = app.updater().map_err(|e| e.to_string())?;
    match updater.check().await {
        Ok(Some(update)) => Ok(UpdateCheckResult {
            available: true,
            current_version,
            version: Some(update.version.clone()),
            notes: update.body.clone(),
        }),
        Ok(None) => Ok(UpdateCheckResult {
            available: false,
            current_version,
            version: None,
            notes: None,
        }),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(not(desktop))]
#[tauri::command]
pub(crate) async fn check_update(app: AppHandle) -> Result<UpdateCheckResult, String> {
    Ok(UpdateCheckResult {
        available: false,
        current_version: app.package_info().version.to_string(),
        version: None,
        notes: None,
    })
}

#[cfg(desktop)]
#[tauri::command]
pub(crate) async fn install_update(app: AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "当前已是最新版本".to_string())?;
    update
        .download_and_install(|_chunk, _total| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    app.restart();
}

#[cfg(not(desktop))]
#[tauri::command]
pub(crate) async fn install_update(_app: AppHandle) -> Result<(), String> {
    Err("updater unsupported on this platform".into())
}

#[cfg(desktop)]
pub(crate) fn spawn_silent_update_check(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        tauri::async_runtime::spawn(async move {
            let updater = match app.updater() {
                Ok(u) => u,
                Err(e) => {
                    eprintln!("quickbar: updater unavailable: {e}");
                    return;
                }
            };
            match updater.check().await {
                Ok(Some(update)) => {
                    let payload = UpdateCheckResult {
                        available: true,
                        current_version: app.package_info().version.to_string(),
                        version: Some(update.version.clone()),
                        notes: update.body.clone(),
                    };
                    let _ = app.emit("update-available", payload);
                }
                Ok(None) => {}
                Err(e) => eprintln!("quickbar: silent update check failed: {e}"),
            }
        });
    });
}

#[cfg(desktop)]
pub(crate) fn tray_check_update(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match check_update(app.clone()).await {
            Ok(result) => {
                let _ = app.emit("update-check-result", result);
            }
            Err(e) => {
                let _ = app.emit(
                    "update-check-result",
                    UpdateCheckResult {
                        available: false,
                        current_version: app.package_info().version.to_string(),
                        version: None,
                        notes: Some(format!("检查失败：{e}")),
                    },
                );
            }
        }
    });
}
