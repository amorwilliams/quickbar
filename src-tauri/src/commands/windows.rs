//! Tauri command handlers (split by domain; signatures unchanged).
#![allow(unused_imports)]
use crate::core;
use crate::{blocking, window_bg_for_resolved, AppState};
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


pub(crate) fn show_settings_window(app: &AppHandle) -> Result<(), String> {
    let Some(win) = app.get_webview_window("settings") else {
        return Err("settings window not found".into());
    };
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    }
    win.show().map_err(|e| e.to_string())?;
    win.set_focus().map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn show_wizard_window(app: &AppHandle) -> Result<(), String> {
    let Some(win) = app.get_webview_window("wizard") else {
        return Err("wizard window not found".into());
    };
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    }
    win.show().map_err(|e| e.to_string())?;
    win.set_focus().map_err(|e| e.to_string())?;
    Ok(())
}

/// Opens Spotlight on the Create tab (creator window merged into Spotlight).
pub(crate) fn show_creator_window(app: &AppHandle) -> Result<(), String> {
    crate::open_spotlight_tab(app, "create");
    let _ = app.emit("creator-opened", ());
    Ok(())
}

pub(crate) fn hide_creator_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("spotlight") {
        let _ = win.hide();
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn open_creator_window(app: AppHandle) -> Result<(), String> {
    show_creator_window(&app)
}

#[tauri::command]
pub(crate) fn close_creator_window(app: AppHandle) -> Result<(), String> {
    hide_creator_window(&app)
}

pub(crate) fn hide_wizard_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("wizard") {
        let _ = win.hide();
    }
    #[cfg(target_os = "macos")]
    {
        let settings_visible = app
            .get_webview_window("settings")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        if !settings_visible {
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn open_settings_window(app: AppHandle) -> Result<(), String> {
    show_settings_window(&app)
}

#[tauri::command]
pub(crate) fn open_wizard_window(app: AppHandle) -> Result<(), String> {
    show_wizard_window(&app)
}

#[tauri::command]
pub(crate) fn close_wizard_window(app: AppHandle) -> Result<(), String> {
    hide_wizard_window(&app)
}
