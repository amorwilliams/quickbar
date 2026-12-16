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
pub(crate) async fn get_wizard_status(
    state: State<'_, Arc<AppState>>,
) -> Result<core::WizardStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.wizard_status())).await
}

#[tauri::command]
pub(crate) async fn set_wizard_completed(
    state: State<'_, Arc<AppState>>,
    completed: bool,
) -> Result<core::WizardStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.set_wizard_completed(completed)).await
}
