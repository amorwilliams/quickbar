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
pub(crate) async fn get_pi_status(state: State<'_, Arc<AppState>>) -> Result<core::PiStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.pi_status())).await
}

#[tauri::command]
pub(crate) async fn configure_pi(
    state: State<'_, Arc<AppState>>,
) -> Result<core::PiConfigureResult, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.pi_configure()).await
}
