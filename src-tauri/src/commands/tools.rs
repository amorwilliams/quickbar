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
pub(crate) async fn list_tools(state: State<'_, Arc<AppState>>) -> Result<Vec<ToolView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.list_tools())).await
}

#[tauri::command]
pub(crate) async fn search_tools(
    state: State<'_, Arc<AppState>>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<core::SearchHit>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.search_tools(&query, limit))).await
}

#[tauri::command]
pub(crate) async fn suggest_tools(
    state: State<'_, Arc<AppState>>,
    query: String,
) -> Result<Vec<core::SuggestionCandidate>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.suggest_tools(&query)).await
}

#[tauri::command]
pub(crate) async fn suggest_cancel(
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let daemon = state.daemon.clone();
    blocking(move || {
        daemon.suggest_cancel();
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn get_ai_suggestions(
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.get_ai_suggestions())).await
}

#[tauri::command]
pub(crate) async fn set_ai_suggestions(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    provider: String,
) -> Result<String, String> {
    let daemon = state.daemon.clone();
    let stored = blocking(move || daemon.set_ai_suggestions(&provider)).await?;
    let _ = app.emit(
        "ai-suggestions-changed",
        serde_json::json!({ "provider": stored }),
    );
    Ok(stored)
}

#[tauri::command]
pub(crate) async fn suggestion_status(
    state: State<'_, Arc<AppState>>,
) -> Result<core::SuggestionProviderStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.suggestion_provider_status())).await
}

#[tauri::command]
pub(crate) async fn list_suggestion_models(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<core::SuggestionModelOption>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.list_suggestion_models())).await
}

#[tauri::command]
pub(crate) async fn get_semantic_settings(
    state: State<'_, Arc<AppState>>,
) -> Result<core::SemanticSettingsView, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.get_semantic_settings())).await
}

#[tauri::command]
pub(crate) async fn refresh_semantic_settings(
    state: State<'_, Arc<AppState>>,
) -> Result<core::SemanticSettingsView, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.refresh_semantic_settings())).await
}

#[tauri::command]
pub(crate) async fn set_semantic_settings(
    state: State<'_, Arc<AppState>>,
    enabled: Option<bool>,
    embedding_model: Option<String>,
    embedding_keep_alive: Option<String>,
) -> Result<core::SemanticSettingsView, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.set_semantic_settings(enabled, embedding_model, embedding_keep_alive))
        .await
}

#[tauri::command]
pub(crate) async fn pull_embedding_model(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    model: String,
) -> Result<crate::core::suggest::OllamaPullResult, String> {
    let daemon = state.daemon.clone();
    let _ = app.emit(
        "ollama-pull-progress",
        serde_json::json!({ "phase": "start", "model": model }),
    );
    let result = blocking(move || daemon.pull_embedding_model(&model)).await?;
    let _ = app.emit(
        "ollama-pull-progress",
        serde_json::json!({
            "phase": if result.ok { "done" } else { "error" },
            "model": result.model,
            "ok": result.ok,
        }),
    );
    Ok(result)
}

#[tauri::command]
pub(crate) async fn get_tool_status(
    state: State<'_, Arc<AppState>>,
    tool_id: Option<String>,
) -> Result<Vec<ToolRuntimeStatus>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.tool_status(tool_id.as_deref())).await
}

#[tauri::command]
pub(crate) async fn run_tool_action(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
    action_id: String,
    model: Option<String>,
    confirmed: Option<bool>,
) -> Result<ActionResult, String> {
    let daemon = state.daemon.clone();
    let confirmed = confirmed.unwrap_or(false);
    blocking(move || {
        daemon.run_with_options(
            &tool_id,
            &action_id,
            model.as_deref(),
            core::audit::ActionSource::Panel,
            confirmed,
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn pin_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
) -> Result<Vec<ToolView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.pin(&tool_id)).await
}

#[tauri::command]
pub(crate) async fn unpin_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
) -> Result<Vec<ToolView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.unpin(&tool_id)).await
}

#[tauri::command]
pub(crate) async fn move_pinned_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
    direction: String,
) -> Result<Vec<ToolView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.move_pin(&tool_id, &direction)).await
}

#[tauri::command]
pub(crate) async fn usage_stats(state: State<'_, Arc<AppState>>) -> Result<Vec<ToolScore>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.stats())).await
}

#[tauri::command]
pub(crate) async fn clear_usage_stats(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.clear_stats()).await
}

#[tauri::command]
pub(crate) async fn reload_tools(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<ToolView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.reload()).await
}

#[tauri::command]
pub(crate) async fn uninstall_user_tool(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<serde_json::Value, String> {
    let daemon = state.daemon.clone();
    let out = blocking(move || daemon.tooldev_uninstall(&id, true)).await?;
    let _ = app.emit("tools-changed", ());
    Ok(out)
}

#[tauri::command]
pub(crate) async fn update_tool_metadata(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    name: String,
    group: Option<String>,
    icon: Option<String>,
    description: Option<String>,
    keywords: Option<Vec<String>>,
    aliases: Option<Vec<String>>,
) -> Result<serde_json::Value, String> {
    let daemon = state.daemon.clone();
    let out = blocking(move || {
        daemon.update_tool_metadata(
            &id,
            &name,
            group.as_deref(),
            icon.as_deref(),
            description.as_deref(),
            keywords.unwrap_or_default(),
            aliases.unwrap_or_default(),
        )
    })
    .await?;
    let _ = app.emit("tools-changed", ());
    Ok(out)
}
