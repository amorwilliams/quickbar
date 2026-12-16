//! Tauri command handlers (split by domain; signatures unchanged).
#![allow(unused_imports)]
use crate::core;
use crate::core::window_state::{
    self, WindowGeometry, SETTINGS_DEFAULT_HEIGHT, SETTINGS_DEFAULT_WIDTH, SETTINGS_MIN_HEIGHT,
    SETTINGS_MIN_WIDTH,
};
use crate::{blocking, window_bg_for_resolved, AppState};
use crate::core::{
    ActionResult, AutostartStatus, Daemon, Prefs, ToolRuntimeStatus, ToolScore, ToolView,
    DEFAULT_CREATOR_SHORTCUT, DEFAULT_GLOBAL_SHORTCUT,
};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewWindow,
};
#[cfg(desktop)]
use tauri_plugin_dialog::DialogExt;
#[cfg(desktop)]
use tauri_plugin_updater::UpdaterExt;

fn monitor_work_area(app: &AppHandle, win: &WebviewWindow) -> (f64, f64, f64, f64) {
    let scale = win.scale_factor().unwrap_or(1.0) as f64;
    if let Ok(Some(mon)) = win.current_monitor() {
        let pos = mon.position();
        let size = mon.size();
        return (
            pos.x as f64 / scale,
            pos.y as f64 / scale,
            size.width as f64 / scale,
            size.height as f64 / scale,
        );
    }
    if let Some(mon) = app.primary_monitor().ok().flatten() {
        let pos = mon.position();
        let size = mon.size();
        return (
            pos.x as f64 / scale,
            pos.y as f64 / scale,
            size.width as f64 / scale,
            size.height as f64 / scale,
        );
    }
    (0.0, 0.0, 1440.0, 900.0)
}

pub(crate) fn read_settings_geometry(win: &WebviewWindow) -> Option<WindowGeometry> {
    let scale = win.scale_factor().ok()? as f64;
    let size = win.outer_size().ok()?;
    let pos = win.outer_position().ok()?;
    Some(WindowGeometry {
        x: pos.x as f64 / scale,
        y: pos.y as f64 / scale,
        width: size.width as f64 / scale,
        height: size.height as f64 / scale,
    })
}

pub(crate) fn apply_settings_geometry(app: &AppHandle, win: &WebviewWindow) {
    let (mx, my, mw, mh) = monitor_work_area(app, win);
    let geo = match window_state::load().settings {
        Some(g) => window_state::clamp_geometry(g, mx, my, mw, mh),
        None => window_state::default_centered(mx, my, mw, mh),
    };
    let _ = win.set_size(LogicalSize::new(
        geo.width.max(SETTINGS_MIN_WIDTH),
        geo.height.max(SETTINGS_MIN_HEIGHT),
    ));
    let _ = win.set_position(LogicalPosition::new(geo.x, geo.y));
    let _ = win.set_min_size(Some(LogicalSize::new(
        SETTINGS_MIN_WIDTH,
        SETTINGS_MIN_HEIGHT,
    )));
}

pub(crate) fn persist_settings_geometry(win: &WebviewWindow, force: bool) {
    let Some(geo) = read_settings_geometry(win) else {
        return;
    };
    if force {
        window_state::force_save_settings_geometry(geo);
    } else {
        window_state::save_settings_geometry(geo);
    }
}

pub(crate) fn show_settings_window(app: &AppHandle) -> Result<(), String> {
    let Some(win) = app.get_webview_window("settings") else {
        return Err("settings window not found".into());
    };
    apply_settings_geometry(app, &win);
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

// Re-export defaults for tests / conf sync.
#[allow(dead_code)]
pub(crate) const SETTINGS_SIZE_HINT: (f64, f64) =
    (SETTINGS_DEFAULT_WIDTH, SETTINGS_DEFAULT_HEIGHT);
