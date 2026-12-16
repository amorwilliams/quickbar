//! Spotlight window show/hide/resize (legacy command names hide_panel / resize_panel).
#![allow(unused_imports)]
use crate::spotlight_glass::{self, SpotlightGlassArgs};
use crate::{spotlight_monitor_for, AppState};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, State};

#[tauri::command]
pub(crate) async fn hide_panel(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("spotlight") {
        let _ = win.hide();
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResizePanelResult {
    pub height: f64,
    pub width: f64,
    /// Logical window top-left after top-anchored resize.
    pub x: f64,
    pub y: f64,
    /// Always true: height changes keep the top edge fixed.
    pub anchor_top: bool,
}

/// Resize Spotlight height to fit content (width stays ~680).
/// Keeps the **top** edge fixed and recenters horizontally (macOS Spotlight).
const WIDTH: f64 = 680.0;
/// Collapsed search-only Spotlight is ~72px; full tools still grow up to MAX.
const MIN_H: f64 = 64.0;
const MAX_CAP: f64 = 900.0;

#[tauri::command]
pub(crate) fn resize_panel(app: AppHandle, height: f64) -> Result<ResizePanelResult, String> {
    let Some(win) = app.get_webview_window("spotlight") else {
        return Ok(ResizePanelResult {
            height,
            width: WIDTH,
            x: 0.0,
            y: 0.0,
            anchor_top: true,
        });
    };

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

    // Preserve current top (logical) before size change.
    let prev_pos = win
        .outer_position()
        .map_err(|e| e.to_string())?;
    let top_y = prev_pos.y as f64 / scale;

    win.set_size(LogicalSize::new(WIDTH, h))
        .map_err(|e| e.to_string())?;

    // Horizontal center on the monitor that contains the current top-left;
    // keep Y so the search field does not jump upward when height grows.
    let (x, y) = place_spotlight_top_anchored(&app, &win, top_y);

    Ok(ResizePanelResult {
        height: h,
        width: WIDTH,
        x,
        y,
        anchor_top: true,
    })
}

/// Place Spotlight horizontally centered on the cursor monitor, at a fixed logical top `top_y`.
pub(crate) fn place_spotlight_top_anchored(
    app: &AppHandle,
    win: &tauri::WebviewWindow,
    top_y: f64,
) -> (f64, f64) {
    let scale = win.scale_factor().unwrap_or(1.0);
    let outer = win.outer_size().ok();
    let monitor = crate::spotlight_monitor_for(app, win);
    let Some(monitor) = monitor else {
        let x = 0.0;
        let y = top_y;
        let _ = win.set_position(LogicalPosition::new(x, y));
        return (x, y);
    };
    let mp = monitor.position();
    let ms = monitor.size();
    let width = outer.map(|o| o.width as f64 / scale).unwrap_or(680.0);
    let mon_x = mp.x as f64 / scale;
    let mon_w = ms.width as f64 / scale;
    let mon_y = mp.y as f64 / scale;
    let mon_h = ms.height as f64 / scale;
    let x = mon_x + (mon_w - width) / 2.0;
    // Clamp top so the window stays on-screen when expanding downward.
    let height = outer.map(|o| o.height as f64 / scale).unwrap_or(64.0);
    let max_top = (mon_y + mon_h - height).max(mon_y);
    let y = top_y.clamp(mon_y, max_top);
    let _ = win.set_position(LogicalPosition::new(x, y));
    (x, y)
}

/// Sync native NSVisualEffectView frames to the search capsule + optional body.
/// Returns `true` when shaped glass was applied (macOS success); `false` keeps CSS tint fallback.
#[tauri::command]
pub(crate) fn set_spotlight_glass(
    app: AppHandle,
    args: SpotlightGlassArgs,
) -> Result<bool, String> {
    let Some(win) = app.get_webview_window("spotlight") else {
        return Ok(false);
    };
    let _ = win.set_background_color(Some(crate::WINDOW_BG_CLEAR));
    // AppKit vibrancy / layer mask must run on the main thread.
    let (tx, rx) = std::sync::mpsc::channel();
    let win2 = win.clone();
    app.run_on_main_thread(move || {
        let ok = match spotlight_glass::apply_shaped_glass(&win2, &args) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("quickbar: set_spotlight_glass failed: {e}");
                false
            }
        };
        let _ = tx.send(ok);
    })
    .map_err(|e| e.to_string())?;
    Ok(rx.recv().unwrap_or(false))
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
