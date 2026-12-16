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
pub(crate) async fn install_dep(
    state: State<'_, Arc<AppState>>,
    package: String,
) -> Result<core::InstallResult, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.install_dep(&package))).await
}

#[tauri::command]
pub(crate) async fn get_tools_dirs(
    state: State<'_, Arc<AppState>>,
) -> Result<core::ToolsDirsView, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.tools_dirs())).await
}

pub(crate) fn open_tools_path(path: &std::path::Path) -> Result<String, String> {
    std::fs::create_dir_all(path).map_err(|e| format!("创建目录失败：{e}"))?;
    open::that(path).map_err(|e| format!("打开工具目录失败：{e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn open_user_tools_dir(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    // Home extension dir (highest priority).
    open_tools_path(&state.daemon.tools_paths.home_dir)
}

#[tauri::command]
pub(crate) fn open_data_tools_dir(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    open_tools_path(&state.daemon.tools_paths.data_dir)
}

#[tauri::command]
pub(crate) async fn get_deps_status(
    state: State<'_, Arc<AppState>>,
) -> Result<core::DepsStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.deps_status())).await
}

#[tauri::command]
pub(crate) async fn get_doctor_report(
    state: State<'_, Arc<AppState>>,
) -> Result<core::DoctorReport, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.doctor())).await
}

#[tauri::command]
pub(crate) async fn get_metrics(
    state: State<'_, Arc<AppState>>,
) -> Result<core::MetricsReport, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.metrics())).await
}

#[tauri::command]
pub(crate) async fn get_permissions_report(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<core::PermissionRow>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.permissions_report())).await
}

#[tauri::command]
pub(crate) async fn install_splash_dep(
    state: State<'_, Arc<AppState>>,
) -> Result<core::InstallResult, String> {
    let daemon = state.daemon.clone();
    // brew install can take minutes — run off the UI thread.
    blocking(move || Ok(daemon.install_dep("splash"))).await
}
