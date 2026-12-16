//! Spotlight window show/hide/resize (legacy command names hide_panel / resize_panel).
#![allow(unused_imports)]
use crate::{center_spotlight_on_cursor_monitor, AppState};
use std::sync::Arc;
use tauri::{AppHandle, LogicalSize, Manager, State};

#[tauri::command]
pub(crate) async fn hide_panel(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("spotlight") {
        let _ = win.hide();
    }
    Ok(())
}

/// Resize Spotlight height to fit content (width stays ~680).
#[tauri::command]
pub(crate) fn resize_panel(app: AppHandle, height: f64) -> Result<(), String> {
    let Some(win) = app.get_webview_window("spotlight") else {
        return Ok(());
    };
    const WIDTH: f64 = 680.0;
    /// Collapsed search-only Spotlight is ~72px; full tools still grow up to MAX.
    const MIN_H: f64 = 64.0;
    const MAX_CAP: f64 = 900.0;

    let scale = win.scale_factor().unwrap_or(1.0);
    let max_h = win
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let avail = (m.size().height as f64 / scale) * 0.70;
            avail.min(MAX_CAP).max(MIN_H)
        })
        .unwrap_or(MAX_CAP);
    let h = height.clamp(MIN_H, max_h);
    win.set_size(LogicalSize::new(WIDTH, h))
        .map_err(|e| e.to_string())?;
    center_spotlight_on_cursor_monitor(&app, &win);
    Ok(())
}

#[tauri::command]
pub(crate) fn open_spotlight_tab(app: AppHandle, tab: String) -> Result<(), String> {
    let t = tab.trim().to_ascii_lowercase();
    let tab = match t.as_str() {
        "tools" | "create" | "history" | "creator" => {
            if t == "creator" {
                "create"
            } else {
                t.as_str()
            }
        }
        _ => "tools",
    };
    crate::open_spotlight_tab(&app, tab);
    Ok(())
}
