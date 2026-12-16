//! Tauri command handlers (split by domain; signatures unchanged).
#![allow(unused_imports)]
use crate::core;
use crate::{apply_windows_background, blocking, window_bg_for_resolved, AppState};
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
pub(crate) async fn get_theme(state: State<'_, Arc<AppState>>) -> Result<core::ThemeStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.get_theme()).await
}

#[tauri::command]
pub(crate) async fn set_theme(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    preference: String,
) -> Result<core::ThemeStatus, String> {
    let pref = core::ThemePreference::parse(&preference).ok_or_else(|| {
        format!("theme preference must be follow_system|light|dark, got {preference}")
    })?;
    let daemon = state.daemon.clone();
    let status = blocking(move || daemon.set_theme(pref)).await?;
    let _ = app.emit(
        "theme-changed",
        serde_json::json!({
            "preference": status.preference_id,
            "preferenceId": status.preference_id,
        }),
    );
    Ok(status)
}

/// Sync native window/webview underlay with the resolved light/dark theme.
#[tauri::command]
pub(crate) fn set_window_background(app: AppHandle, theme: String) -> Result<(), String> {
    let resolved = if theme.eq_ignore_ascii_case("light") {
        "light"
    } else if theme.eq_ignore_ascii_case("dark") {
        "dark"
    } else {
        return Err(format!("theme must be light|dark, got {theme}"));
    };
    apply_windows_background(&app, resolved);
    Ok(())
}

/// Spotlight surface opacity percent (55–100).
#[tauri::command]
pub(crate) async fn get_spotlight_opacity(
    state: State<'_, Arc<AppState>>,
) -> Result<u8, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.get_spotlight_opacity())).await
}

#[tauri::command]
pub(crate) async fn set_spotlight_opacity(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    percent: u8,
) -> Result<u8, String> {
    let daemon = state.daemon.clone();
    let next = blocking(move || daemon.set_spotlight_opacity(percent)).await?;
    let _ = app.emit(
        "spotlight-opacity-changed",
        serde_json::json!({ "percent": next, "opacity": next }),
    );
    Ok(next)
}
