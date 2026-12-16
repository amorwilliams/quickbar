//! Tauri command handlers (split by domain; signatures unchanged).
#![allow(unused_imports)]
use crate::core;
use crate::{position_panel_near_tray, AppState};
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
pub(crate) async fn hide_panel(app: AppHandle) -> Result<(), String> {
    if let Some(panel) = app.get_webview_window("panel") {
        let _ = panel.hide();
    }
    Ok(())
}

/// Resize the tray panel height to fit content (width stays 300).
/// Runs on the command thread (main); does not block on IPC/disk.
#[tauri::command]
pub(crate) fn resize_panel(app: AppHandle, height: f64) -> Result<(), String> {
    let Some(panel) = app.get_webview_window("panel") else {
        return Ok(());
    };
    const WIDTH: f64 = 300.0;
    /// Fit collapsed chrome without a large empty band under the footer.
    const MIN_H: f64 = 140.0;
    const MAX_CAP: f64 = 640.0;

    let scale = panel.scale_factor().unwrap_or(1.0);
    let max_h = panel
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let avail = (m.size().height as f64 / scale) - 80.0;
            avail.min(MAX_CAP).max(MIN_H)
        })
        .unwrap_or(MAX_CAP);
    let h = height.clamp(MIN_H, max_h);
    panel
        .set_size(LogicalSize::new(WIDTH, h))
        .map_err(|e| e.to_string())?;
    // Keep top edge under the tray after height changes.
    position_panel_near_tray(&app, &panel);
    Ok(())
}
