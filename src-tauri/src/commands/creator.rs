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
pub(crate) async fn get_creator_bootstrap(
    state: State<'_, Arc<AppState>>,
) -> Result<core::CreatorBootstrap, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.creator_bootstrap())).await
}

#[tauri::command]
pub(crate) async fn get_creator_providers(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<core::ProviderStatus>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.creator_providers())).await
}

#[tauri::command]
pub(crate) async fn get_creator_draft(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<core::CreatorDraftView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.creator_draft())).await
}

#[tauri::command]
pub(crate) async fn creator_start(
    state: State<'_, Arc<AppState>>,
    prompt: String,
    provider: Option<String>,
    runtime: Option<String>,
    tool_id: Option<String>,
    name: Option<String>,
    model: Option<String>,
    timeout_secs: Option<u64>,
    retry_errors: Option<String>,
) -> Result<core::CreatorDraftView, String> {
    let daemon = state.daemon.clone();
    let provider = provider.unwrap_or_else(|| "pi".into());
    blocking(move || {
        daemon.creator_start(
            &provider,
            &prompt,
            runtime,
            tool_id,
            name,
            model,
            timeout_secs,
            retry_errors,
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn creator_cancel(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<core::CreatorDraftView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.creator_cancel())).await
}

#[tauri::command]
pub(crate) async fn creator_discard(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<core::CreatorDraftView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.creator_discard())).await
}

#[tauri::command]
pub(crate) async fn creator_retry(
    state: State<'_, Arc<AppState>>,
) -> Result<core::CreatorDraftView, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.creator_retry()).await
}

#[tauri::command]
pub(crate) async fn creator_test(
    state: State<'_, Arc<AppState>>,
    action: Option<String>,
) -> Result<core::CreatorDraftView, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.creator_test(action.as_deref())).await
}

#[tauri::command]
pub(crate) async fn creator_install(
    state: State<'_, Arc<AppState>>,
    force: Option<bool>,
) -> Result<core::CreatorDraftView, String> {
    let daemon = state.daemon.clone();
    let force = force.unwrap_or(false);
    blocking(move || daemon.creator_install(force)).await
}

#[tauri::command]
pub(crate) fn resize_creator(app: AppHandle, height: f64) -> Result<(), String> {
    let Some(win) = app.get_webview_window("creator") else {
        return Err("creator window not found".into());
    };
    let h = height.clamp(280.0, 720.0);
    win.set_size(LogicalSize::new(560.0, h))
        .map_err(|e| e.to_string())?;
    Ok(())
}

