//! Tauri command handlers (split by domain; signatures unchanged).
#![allow(unused_imports)]
use crate::core;
use crate::{blocking, shortcut_display, status_from_prefs, toggle_panel, AppState, GlobalShortcutStatus};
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
pub(crate) fn get_global_shortcut(state: State<'_, Arc<AppState>>) -> GlobalShortcutStatus {
    state.shortcut.lock().status.clone()
}

#[tauri::command]
pub(crate) fn set_global_shortcut(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    accelerator: Option<String>,
    clear: Option<bool>,
    restore_default: Option<bool>,
) -> Result<GlobalShortcutStatus, String> {
    let mut prefs = Prefs::load();
    if restore_default.unwrap_or(false) {
        prefs.global_shortcut = None;
    } else if clear.unwrap_or(false) {
        prefs.global_shortcut = Some(String::new());
    } else if let Some(raw) = accelerator {
        let trimmed = raw.trim().to_string();
        if trimmed.is_empty() {
            prefs.global_shortcut = Some(String::new());
        } else if trimmed.eq_ignore_ascii_case(DEFAULT_GLOBAL_SHORTCUT) {
            prefs.global_shortcut = None;
        } else {
            prefs.global_shortcut = Some(trimmed);
        }
    } else {
        return Err("provide accelerator, clear, or restoreDefault".into());
    }
    prefs.save().map_err(|e| e.to_string())?;
    let status = apply_global_shortcut(&app, &state);
    Ok(status)
}

#[tauri::command]
pub(crate) fn open_path(path: String) -> Result<(), String> {
    let p = path.trim();
    if p.is_empty() {
        return Err("path required".into());
    }
    if !std::path::Path::new(p).exists() {
        return Err(format!("path not found: {p}"));
    }
    open::that(p).map_err(|e| format!("open {p}: {e}"))
}

#[cfg(desktop)]
pub(crate) fn apply_global_shortcut(app: &AppHandle, state: &AppState) -> GlobalShortcutStatus {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

    let prefs = Prefs::load();
    let desired = core::resolved_global_shortcut(&prefs);
    let desired_creator = core::resolved_creator_shortcut(&prefs);

    // Unregister previous accelerators if any.
    {
        let mut rt = state.shortcut.lock();
        for prev in [
            rt.registered_accel.take(),
            rt.registered_creator_accel.take(),
        ]
        .into_iter()
        .flatten()
        {
            if let Err(e) = app.global_shortcut().unregister(prev.as_str()) {
                eprintln!("quickbar: unregister shortcut `{prev}`: {e}");
            }
        }
    }

    let mut registered = false;
    let mut error = None;
    match desired.as_deref() {
        None => {}
        Some(accel) => match app.global_shortcut().on_shortcut(accel, |app, _s, event| {
            if event.state == ShortcutState::Pressed {
                toggle_panel(app);
            }
        }) {
            Ok(()) => {
                registered = true;
                state.shortcut.lock().registered_accel = Some(accel.to_string());
                eprintln!("quickbar: global shortcut registered: {accel}");
            }
            Err(e) => {
                let msg = format!("注册失败（可能被占用）：{e}");
                eprintln!("quickbar: global shortcut `{accel}`: {msg}");
                error = Some(msg);
            }
        },
    }

    let mut creator_registered = false;
    let mut creator_error = None;
    match desired_creator.as_deref() {
        None => {}
        Some(accel) => {
            // Soft-fail if same as panel shortcut.
            if desired.as_deref() == Some(accel) {
                creator_error = Some("与面板快捷键冲突，已跳过创建工具快捷键".into());
            } else {
                match app.global_shortcut().on_shortcut(accel, |app, _s, event| {
                    if event.state == ShortcutState::Pressed {
                        let _ = super::windows::show_creator_window(app);
                    }
                }) {
                    Ok(()) => {
                        creator_registered = true;
                        state.shortcut.lock().registered_creator_accel = Some(accel.to_string());
                        eprintln!("quickbar: creator shortcut registered: {accel}");
                    }
                    Err(e) => {
                        let msg = format!("创建工具快捷键注册失败（可能被占用）：{e}");
                        eprintln!("quickbar: creator shortcut `{accel}`: {msg}");
                        creator_error = Some(msg);
                    }
                }
            }
        }
    }

    let status = status_from_prefs(&prefs, registered, error);
    let creator_status = GlobalShortcutStatus {
        accelerator: desired_creator.clone(),
        display: shortcut_display(desired_creator.as_deref()),
        default: core::DEFAULT_CREATOR_SHORTCUT.into(),
        enabled: desired_creator.is_some(),
        registered: creator_registered,
        error: creator_error,
    };
    {
        let mut rt = state.shortcut.lock();
        rt.status = status.clone();
        rt.creator_status = creator_status.clone();
    }
    let _ = app.emit("shortcut-status", status.clone());
    let _ = app.emit("creator-shortcut-status", creator_status);
    status
}

#[cfg(not(desktop))]
pub(crate) fn apply_global_shortcut(_app: &AppHandle, state: &AppState) -> GlobalShortcutStatus {
    let prefs = Prefs::load();
    let status = status_from_prefs(&prefs, false, Some("当前平台不支持全局快捷键".into()));
    let creator_status = GlobalShortcutStatus {
        accelerator: None,
        display: "不支持".into(),
        default: core::DEFAULT_CREATOR_SHORTCUT.into(),
        enabled: false,
        registered: false,
        error: Some("当前平台不支持全局快捷键".into()),
    };
    let mut rt = state.shortcut.lock();
    rt.status = status.clone();
    rt.creator_status = creator_status;
    status
}

#[tauri::command]
pub(crate) fn get_creator_shortcut(state: State<'_, Arc<AppState>>) -> GlobalShortcutStatus {
    state.shortcut.lock().creator_status.clone()
}

#[tauri::command]
pub(crate) fn set_creator_shortcut(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    accelerator: Option<String>,
    clear: Option<bool>,
    restore_default: Option<bool>,
) -> Result<GlobalShortcutStatus, String> {
    let mut prefs = Prefs::load();
    if restore_default.unwrap_or(false) {
        prefs.creator_shortcut = None;
    } else if clear.unwrap_or(false) {
        prefs.creator_shortcut = Some(String::new());
    } else if let Some(raw) = accelerator {
        let trimmed = raw.trim().to_string();
        if trimmed.is_empty() {
            prefs.creator_shortcut = Some(String::new());
        } else if trimmed.eq_ignore_ascii_case(core::DEFAULT_CREATOR_SHORTCUT) {
            prefs.creator_shortcut = None;
        } else {
            prefs.creator_shortcut = Some(trimmed);
        }
    } else {
        return Err("provide accelerator, clear, or restoreDefault".into());
    }
    prefs.save().map_err(|e| e.to_string())?;
    let _ = apply_global_shortcut(&app, &state);
    Ok(state.shortcut.lock().creator_status.clone())
}

