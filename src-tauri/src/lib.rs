pub mod core;
pub mod plugins;

use core::{
    clear_runtime, clear_runtime_if_ours, daemon_reachable, ipc, read_runtime, ToolsPaths,
    runtime, ActionResult, AutostartStatus, Daemon, Prefs, ToolRuntimeStatus, ToolScore,
    ToolView, DEFAULT_GLOBAL_SHORTCUT,
};

use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use serde::Serialize;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    utils::config::Color,
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, RunEvent, State, WebviewWindow,
};

/// Match CSS `--bg` so window/webview growth never flashes the wrong underlay.
const WINDOW_BG_DARK: Color = Color(0x15, 0x17, 0x1c, 0xff);
const WINDOW_BG_LIGHT: Color = Color(0xf5, 0xf6, 0xf8, 0xff);

fn window_bg_for_resolved(resolved: &str) -> Color {
    if resolved.eq_ignore_ascii_case("light") {
        WINDOW_BG_LIGHT
    } else {
        WINDOW_BG_DARK
    }
}

fn apply_windows_background(app: &AppHandle, resolved: &str) {
    let color = window_bg_for_resolved(resolved);
    for label in ["panel", "settings", "wizard", "creator"] {
        if let Some(win) = app.get_webview_window(label) {
            if let Err(e) = win.set_background_color(Some(color)) {
                eprintln!("quickbar: {label} set_background_color failed: {e}");
            }
        }
    }
}
#[cfg(desktop)]
use tauri_plugin_dialog::DialogExt;
#[cfg(desktop)]
use tauri_plugin_updater::UpdaterExt;

pub use core::{load_tools, run_action};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateCheckResult {
    available: bool,
    current_version: String,
    version: Option<String>,
    notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DirPickResult {
    /// None when the user cancelled the dialog.
    cancelled: bool,
    config: Option<core::SplashConfigView>,
    models_count: Option<usize>,
    models_error: Option<String>,
    path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GlobalShortcutStatus {
    /// Accelerator currently intended (None = disabled).
    accelerator: Option<String>,
    /// Human-readable label for settings UI.
    display: String,
    default: String,
    enabled: bool,
    registered: bool,
    error: Option<String>,
}

struct ShortcutRuntime {
    /// Last accelerator successfully registered with the OS (if any).
    registered_accel: Option<String>,
    registered_creator_accel: Option<String>,
    status: GlobalShortcutStatus,
    creator_status: GlobalShortcutStatus,
}

struct AppState {
    daemon: Arc<Daemon>,
    shortcut: Mutex<ShortcutRuntime>,
}

fn shortcut_display(accel: Option<&str>) -> String {
    match accel {
        None => "已禁用".into(),
        Some(a) => a
            .replace("CommandOrControl", "Cmd/Ctrl")
            .replace("Command", "⌘")
            .replace("Control", "Ctrl")
            .replace("Shift", "⇧")
            .replace("Alt", "⌥")
            .replace('+', ""),
    }
}

fn status_from_prefs(prefs: &Prefs, registered: bool, error: Option<String>) -> GlobalShortcutStatus {
    let accelerator = core::resolved_global_shortcut(prefs);
    let enabled = accelerator.is_some();
    GlobalShortcutStatus {
        display: shortcut_display(accelerator.as_deref()),
        default: DEFAULT_GLOBAL_SHORTCUT.to_string(),
        enabled,
        registered: registered && enabled,
        accelerator,
        error,
    }
}

/// Run blocking work off the UI/main thread so the panel stays responsive.
async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn list_tools(state: State<'_, Arc<AppState>>) -> Result<Vec<ToolView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.list_tools())).await
}

#[tauri::command]
async fn get_tool_status(
    state: State<'_, Arc<AppState>>,
    tool_id: Option<String>,
) -> Result<Vec<ToolRuntimeStatus>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.tool_status(tool_id.as_deref())).await
}

#[tauri::command]
async fn run_tool_action(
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
async fn pin_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
) -> Result<Vec<ToolView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.pin(&tool_id)).await
}

#[tauri::command]
async fn unpin_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
) -> Result<Vec<ToolView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.unpin(&tool_id)).await
}

#[tauri::command]
async fn move_pinned_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
    direction: String,
) -> Result<Vec<ToolView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.move_pin(&tool_id, &direction)).await
}

#[tauri::command]
async fn usage_stats(state: State<'_, Arc<AppState>>) -> Result<Vec<ToolScore>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.stats())).await
}

#[tauri::command]
async fn clear_usage_stats(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.clear_stats()).await
}

#[tauri::command]
async fn hide_panel(app: AppHandle) -> Result<(), String> {
    if let Some(panel) = app.get_webview_window("panel") {
        let _ = panel.hide();
    }
    Ok(())
}

/// Resize the tray panel height to fit content (width stays 300).
/// Runs on the command thread (main); does not block on IPC/disk.
#[tauri::command]
fn resize_panel(app: AppHandle, height: f64) -> Result<(), String> {
    let Some(panel) = app.get_webview_window("panel") else {
        return Ok(());
    };
    const WIDTH: f64 = 300.0;
    /// Fit collapsed chrome without a large empty band under the footer.
    const MIN_H: f64 = 140.0;
    const MAX_CAP: f64 = 640.0;

    let scale = panel.scale_factor().unwrap_or(1.0);
    let max_h = panel
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let avail = (m.size().height as f64 / scale) - 80.0;
            avail.min(MAX_CAP).max(MIN_H)
        })
        .unwrap_or(MAX_CAP);
    let h = height.clamp(MIN_H, max_h);
    panel
        .set_size(LogicalSize::new(WIDTH, h))
        .map_err(|e| e.to_string())?;
    // Keep top edge under the tray after height changes.
    position_panel_near_tray(&app, &panel);
    Ok(())
}

#[tauri::command]
fn get_global_shortcut(state: State<'_, Arc<AppState>>) -> GlobalShortcutStatus {
    state.shortcut.lock().status.clone()
}

#[tauri::command]
fn set_global_shortcut(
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
fn open_path(path: String) -> Result<(), String> {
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
fn apply_global_shortcut(app: &AppHandle, state: &AppState) -> GlobalShortcutStatus {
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
                        let _ = show_creator_window(app);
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
fn apply_global_shortcut(_app: &AppHandle, state: &AppState) -> GlobalShortcutStatus {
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
async fn get_autostart(state: State<'_, Arc<AppState>>) -> Result<AutostartStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.get_autostart()).await
}

#[tauri::command]
async fn set_autostart(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<AutostartStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.set_autostart(enabled)).await
}

#[tauri::command]
async fn get_theme(state: State<'_, Arc<AppState>>) -> Result<core::ThemeStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.get_theme()).await
}

#[tauri::command]
async fn set_theme(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    preference: String,
) -> Result<core::ThemeStatus, String> {
    let pref = core::ThemePreference::parse(&preference).ok_or_else(|| {
        format!("theme preference must be follow_system|light|dark, got {preference}")
    })?;
    let daemon = state.daemon.clone();
    let status = blocking(move || daemon.set_theme(pref)).await?;
    let _ = app.emit(
        "theme-changed",
        serde_json::json!({
            "preference": status.preference_id,
            "preferenceId": status.preference_id,
        }),
    );
    Ok(status)
}

/// Sync native window/webview underlay with the resolved light/dark theme.
#[tauri::command]
fn set_window_background(app: AppHandle, theme: String) -> Result<(), String> {
    let resolved = if theme.eq_ignore_ascii_case("light") {
        "light"
    } else if theme.eq_ignore_ascii_case("dark") {
        "dark"
    } else {
        return Err(format!("theme must be light|dark, got {theme}"));
    };
    apply_windows_background(&app, resolved);
    Ok(())
}

#[tauri::command]
async fn list_splash_models(
    state: State<'_, Arc<AppState>>,
    tool_id: Option<String>,
) -> Result<Vec<core::ModelListing>, String> {
    let daemon = state.daemon.clone();
    let id = tool_id.unwrap_or_else(|| "splash".into());
    blocking(move || daemon.list_models(&id)).await
}

#[tauri::command]
async fn get_splash_config(
    state: State<'_, Arc<AppState>>,
) -> Result<core::SplashConfigView, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.splash_config(None)).await
}

#[tauri::command]
async fn set_splash_config(
    state: State<'_, Arc<AppState>>,
    models_root: Option<String>,
    draft_root: Option<String>,
    clear_models_root: Option<bool>,
    clear_draft_root: Option<bool>,
) -> Result<core::SplashConfigView, String> {
    let daemon = state.daemon.clone();
    blocking(move || {
        if clear_models_root.unwrap_or(false) {
            daemon.config_unset("splash-models-root")?;
        } else if let Some(v) = models_root {
            daemon.config_set("splash-models-root", &v)?;
        }
        if clear_draft_root.unwrap_or(false) {
            daemon.config_unset("splash-draft-root")?;
        } else if let Some(v) = draft_root {
            daemon.config_set("splash-draft-root", &v)?;
        }
        daemon.splash_config(None)
    })
    .await
}

fn folder_path_from_dialog(app: &AppHandle, title: &str) -> Result<Option<String>, String> {
    #[cfg(desktop)]
    {
        let picked = app
            .dialog()
            .file()
            .set_title(title)
            .blocking_pick_folder();
        let Some(file_path) = picked else {
            return Ok(None);
        };
        let path = file_path
            .into_path()
            .map_err(|e| format!("invalid folder path: {e}"))?;
        Ok(Some(path.to_string_lossy().into_owned()))
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, title);
        Err("folder picker unsupported".into())
    }
}

fn after_models_path_change(daemon: &Daemon) -> (Option<usize>, Option<String>) {
    match daemon.list_models("splash") {
        Ok(m) => (Some(m.len()), None),
        Err(e) => (Some(0), Some(e)),
    }
}

#[tauri::command]
fn pick_splash_models_dir(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<DirPickResult, String> {
    let Some(path) = folder_path_from_dialog(&app, "选择 Splash 模型目录")? else {
        return Ok(DirPickResult {
            cancelled: true,
            config: None,
            models_count: None,
            models_error: None,
            path: None,
        });
    };
    let config = state.daemon.config_set("splash-models-root", &path)?;
    let (models_count, models_error) = after_models_path_change(&state.daemon);
    let _ = app.emit("tools-changed", ());
    Ok(DirPickResult {
        cancelled: false,
        config: Some(config),
        models_count,
        models_error,
        path: Some(path),
    })
}

#[tauri::command]
fn pick_splash_draft_dir(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<DirPickResult, String> {
    let Some(path) = folder_path_from_dialog(&app, "选择 Splash Draft 目录")? else {
        return Ok(DirPickResult {
            cancelled: true,
            config: None,
            models_count: None,
            models_error: None,
            path: None,
        });
    };
    let config = state.daemon.config_set("splash-draft-root", &path)?;
    let (models_count, models_error) = after_models_path_change(&state.daemon);
    let _ = app.emit("tools-changed", ());
    Ok(DirPickResult {
        cancelled: false,
        config: Some(config),
        models_count,
        models_error,
        path: Some(path),
    })
}

#[tauri::command]
fn clear_splash_draft_dir(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<DirPickResult, String> {
    let config = state.daemon.config_unset("splash-draft-root")?;
    let (models_count, models_error) = after_models_path_change(&state.daemon);
    let _ = app.emit("tools-changed", ());
    Ok(DirPickResult {
        cancelled: false,
        config: Some(config),
        models_count,
        models_error,
        path: None,
    })
}

#[tauri::command]
fn clear_splash_models_dir(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<DirPickResult, String> {
    let config = state.daemon.config_unset("splash-models-root")?;
    let (models_count, models_error) = after_models_path_change(&state.daemon);
    let _ = app.emit("tools-changed", ());
    Ok(DirPickResult {
        cancelled: false,
        config: Some(config),
        models_count,
        models_error,
        path: None,
    })
}

fn show_settings_window(app: &AppHandle) -> Result<(), String> {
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

fn show_wizard_window(app: &AppHandle) -> Result<(), String> {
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

fn show_creator_window(app: &AppHandle) -> Result<(), String> {
    let Some(win) = app.get_webview_window("creator") else {
        return Err("creator window not found".into());
    };
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    }
    // Apply theme underlay before show to avoid white flash.
    let resolved = match Prefs::load().theme {
        Some(core::ThemePreference::Light) => "light",
        Some(core::ThemePreference::Dark) => "dark",
        _ => "dark",
    };
    let _ = win.set_background_color(Some(window_bg_for_resolved(resolved)));
    let _ = win.center();
    win.show().map_err(|e| e.to_string())?;
    win.set_focus().map_err(|e| e.to_string())?;
    let _ = app.emit("creator-opened", ());
    Ok(())
}

fn hide_creator_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("creator") {
        let _ = win.hide();
    }
    #[cfg(target_os = "macos")]
    {
        let settings_visible = app
            .get_webview_window("settings")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        let wizard_visible = app
            .get_webview_window("wizard")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        if !settings_visible && !wizard_visible {
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
        }
    }
    Ok(())
}

#[tauri::command]
fn open_creator_window(app: AppHandle) -> Result<(), String> {
    show_creator_window(&app)
}

#[tauri::command]
fn close_creator_window(app: AppHandle) -> Result<(), String> {
    hide_creator_window(&app)
}

#[tauri::command]
async fn get_creator_bootstrap(
    state: State<'_, Arc<AppState>>,
) -> Result<core::CreatorBootstrap, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.creator_bootstrap())).await
}

#[tauri::command]
async fn get_creator_providers(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<core::ProviderStatus>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.creator_providers())).await
}

#[tauri::command]
async fn get_creator_draft(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<core::CreatorDraftView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.creator_draft())).await
}

#[tauri::command]
async fn creator_start(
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
async fn creator_cancel(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<core::CreatorDraftView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.creator_cancel())).await
}

#[tauri::command]
async fn creator_discard(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<core::CreatorDraftView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.creator_discard())).await
}

#[tauri::command]
async fn creator_retry(
    state: State<'_, Arc<AppState>>,
) -> Result<core::CreatorDraftView, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.creator_retry()).await
}

#[tauri::command]
async fn creator_test(
    state: State<'_, Arc<AppState>>,
    action: Option<String>,
) -> Result<core::CreatorDraftView, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.creator_test(action.as_deref())).await
}

#[tauri::command]
async fn creator_install(
    state: State<'_, Arc<AppState>>,
    force: Option<bool>,
) -> Result<core::CreatorDraftView, String> {
    let daemon = state.daemon.clone();
    let force = force.unwrap_or(false);
    blocking(move || daemon.creator_install(force)).await
}

#[tauri::command]
fn get_creator_shortcut(state: State<'_, Arc<AppState>>) -> GlobalShortcutStatus {
    state.shortcut.lock().creator_status.clone()
}

#[tauri::command]
fn set_creator_shortcut(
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

#[tauri::command]
fn resize_creator(app: AppHandle, height: f64) -> Result<(), String> {
    let Some(win) = app.get_webview_window("creator") else {
        return Err("creator window not found".into());
    };
    let h = height.clamp(280.0, 720.0);
    win.set_size(LogicalSize::new(560.0, h))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn hide_wizard_window(app: &AppHandle) -> Result<(), String> {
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
fn open_settings_window(app: AppHandle) -> Result<(), String> {
    show_settings_window(&app)
}

#[tauri::command]
fn open_wizard_window(app: AppHandle) -> Result<(), String> {
    show_wizard_window(&app)
}

#[tauri::command]
fn close_wizard_window(app: AppHandle) -> Result<(), String> {
    hide_wizard_window(&app)
}

#[tauri::command]
async fn get_wizard_status(
    state: State<'_, Arc<AppState>>,
) -> Result<core::WizardStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.wizard_status())).await
}

#[tauri::command]
async fn set_wizard_completed(
    state: State<'_, Arc<AppState>>,
    completed: bool,
) -> Result<core::WizardStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.set_wizard_completed(completed)).await
}

#[tauri::command]
async fn install_dep(
    state: State<'_, Arc<AppState>>,
    package: String,
) -> Result<core::InstallResult, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.install_dep(&package))).await
}

#[tauri::command]
async fn get_tools_dirs(
    state: State<'_, Arc<AppState>>,
) -> Result<core::ToolsDirsView, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.tools_dirs())).await
}

fn open_tools_path(path: &std::path::Path) -> Result<String, String> {
    std::fs::create_dir_all(path).map_err(|e| format!("创建目录失败：{e}"))?;
    open::that(path).map_err(|e| format!("打开工具目录失败：{e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn open_user_tools_dir(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    // Home extension dir (highest priority).
    open_tools_path(&state.daemon.tools_paths.home_dir)
}

#[tauri::command]
fn open_data_tools_dir(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    open_tools_path(&state.daemon.tools_paths.data_dir)
}

#[tauri::command]
async fn get_deps_status(
    state: State<'_, Arc<AppState>>,
) -> Result<core::DepsStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.deps_status())).await
}

#[tauri::command]
async fn get_doctor_report(
    state: State<'_, Arc<AppState>>,
) -> Result<core::DoctorReport, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.doctor())).await
}

#[tauri::command]
async fn get_metrics(
    state: State<'_, Arc<AppState>>,
) -> Result<core::MetricsReport, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.metrics())).await
}

#[tauri::command]
async fn get_permissions_report(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<core::PermissionRow>, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.permissions_report())).await
}

#[tauri::command]
async fn get_audit_tail(
    state: State<'_, Arc<AppState>>,
    limit: Option<usize>,
) -> Result<Vec<serde_json::Value>, String> {
    let daemon = state.daemon.clone();
    let limit = limit.unwrap_or(40);
    blocking(move || daemon.audit_tail(limit)).await
}

#[tauri::command]
fn open_audit_log() -> Result<String, String> {
    let path = core::audit::audit_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if !path.exists() {
        std::fs::write(&path, "").map_err(|e| e.to_string())?;
    }
    open::that(&path).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn open_daemon_log() -> Result<String, String> {
    let path = core::logging::daemon_log_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if !path.exists() {
        std::fs::write(&path, "").map_err(|e| e.to_string())?;
    }
    open::that(&path).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
async fn reset_prefs(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.reset_prefs()).await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportDiagnosticsResult {
    cancelled: bool,
    path: Option<String>,
}

#[tauri::command]
fn export_diagnostics(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<ExportDiagnosticsResult, String> {
    let version = app.package_info().version.to_string();
    let body = state.daemon.diagnostics_text(&version);
    let stamp = std::process::Command::new("date")
        .arg("+%Y%m%d-%H%M%S")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "now".into());
    let default_name = format!("quickbar-diagnostics-{stamp}.txt");

    #[cfg(desktop)]
    {
        let picked = app
            .dialog()
            .file()
            .set_file_name(&default_name)
            .add_filter("Text", &["txt"])
            .blocking_save_file();
        let Some(file_path) = picked else {
            return Ok(ExportDiagnosticsResult {
                cancelled: true,
                path: None,
            });
        };
        let path = file_path
            .into_path()
            .map_err(|e| format!("invalid save path: {e}"))?;
        std::fs::write(&path, body).map_err(|e| format!("write {}: {e}", path.display()))?;
        Ok(ExportDiagnosticsResult {
            cancelled: false,
            path: Some(path.to_string_lossy().into_owned()),
        })
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, body, default_name);
        Err("export unsupported".into())
    }
}

#[tauri::command]
fn open_data_dir(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    let dir = state.daemon.prefs_info().data_dir;
    open::that(&dir).map_err(|e| format!("open {dir}: {e}"))?;
    Ok(dir)
}

#[tauri::command]
async fn install_splash_dep(
    state: State<'_, Arc<AppState>>,
) -> Result<core::InstallResult, String> {
    let daemon = state.daemon.clone();
    // brew install can take minutes — run off the UI thread.
    blocking(move || Ok(daemon.install_dep("splash"))).await
}

#[tauri::command]
async fn get_pi_status(state: State<'_, Arc<AppState>>) -> Result<core::PiStatus, String> {
    let daemon = state.daemon.clone();
    blocking(move || Ok(daemon.pi_status())).await
}

#[tauri::command]
async fn configure_pi(
    state: State<'_, Arc<AppState>>,
) -> Result<core::PiConfigureResult, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.pi_configure()).await
}

#[tauri::command]
async fn reload_tools(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<ToolView>, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.reload()).await
}

#[tauri::command]
fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[cfg(desktop)]
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<UpdateCheckResult, String> {
    let current_version = app.package_info().version.to_string();
    let updater = app.updater().map_err(|e| e.to_string())?;
    match updater.check().await {
        Ok(Some(update)) => Ok(UpdateCheckResult {
            available: true,
            current_version,
            version: Some(update.version.clone()),
            notes: update.body.clone(),
        }),
        Ok(None) => Ok(UpdateCheckResult {
            available: false,
            current_version,
            version: None,
            notes: None,
        }),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(not(desktop))]
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<UpdateCheckResult, String> {
    Ok(UpdateCheckResult {
        available: false,
        current_version: app.package_info().version.to_string(),
        version: None,
        notes: None,
    })
}

#[cfg(desktop)]
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "当前已是最新版本".to_string())?;
    update
        .download_and_install(|_chunk, _total| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    app.restart();
}

#[cfg(not(desktop))]
#[tauri::command]
async fn install_update(_app: AppHandle) -> Result<(), String> {
    Err("updater unsupported on this platform".into())
}

#[cfg(desktop)]
fn spawn_silent_update_check(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        tauri::async_runtime::spawn(async move {
            let updater = match app.updater() {
                Ok(u) => u,
                Err(e) => {
                    eprintln!("quickbar: updater unavailable: {e}");
                    return;
                }
            };
            match updater.check().await {
                Ok(Some(update)) => {
                    let payload = UpdateCheckResult {
                        available: true,
                        current_version: app.package_info().version.to_string(),
                        version: Some(update.version.clone()),
                        notes: update.body.clone(),
                    };
                    let _ = app.emit("update-available", payload);
                }
                Ok(None) => {}
                Err(e) => eprintln!("quickbar: silent update check failed: {e}"),
            }
        });
    });
}

#[cfg(desktop)]
fn tray_check_update(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match check_update(app.clone()).await {
            Ok(result) => {
                let _ = app.emit("update-check-result", result);
            }
            Err(e) => {
                let _ = app.emit(
                    "update-check-result",
                    UpdateCheckResult {
                        available: false,
                        current_version: app.package_info().version.to_string(),
                        version: None,
                        notes: Some(format!("检查失败：{e}")),
                    },
                );
            }
        }
    });
}

fn toggle_panel(app: &AppHandle) {
    if let Some(panel) = app.get_webview_window("panel") {
        match panel.is_visible() {
            Ok(true) => {
                let _ = panel.hide();
            }
            _ => {
                position_panel_near_tray(app, &panel);
                let _ = panel.show();
                let _ = panel.set_focus();
                let _ = app.emit("panel-shown", ());
            }
        }
    }
}

fn position_panel_near_tray(app: &AppHandle, panel: &WebviewWindow) {
    let tray = app.tray_by_id("main");
    let size = panel.outer_size().ok();
    let scale = panel.scale_factor().unwrap_or(1.0);

    if let Some(tray) = tray {
        if let Ok(Some(rect)) = tray.rect() {
            if let Some(size) = size {
                let pos = rect.position.to_physical::<f64>(scale);
                let tray_size = rect.size.to_physical::<f64>(scale);
                let x = pos.x + (tray_size.width / 2.0) - (size.width as f64 / 2.0);
                let y = pos.y + tray_size.height + 6.0 * scale;
                let _ = panel.set_position(PhysicalPosition::new(x as i32, y as i32));
                return;
            }
        }
    }

    if let Ok(Some(monitor)) = panel.current_monitor() {
        if let Some(size) = size {
            let screen = monitor.size();
            let x = screen.width as i32 - size.width as i32 - (16.0 * scale) as i32;
            let y = (28.0 * scale) as i32;
            let _ = panel.set_position(PhysicalPosition::new(x, y));
        }
    }
}

fn start_tools_watcher(app: AppHandle, watch_dirs: Vec<PathBuf>, daemon: Arc<Daemon>) {
    std::thread::spawn(move || {
        use notify::{RecommendedWatcher, RecursiveMode, Watcher};

        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = match RecommendedWatcher::new(
            move |res| {
                let _ = tx.send(res);
            },
            notify::Config::default(),
        ) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("quickbar: file watcher init failed: {e}");
                return;
            }
        };

        let mut watched = 0usize;
        for dir in &watch_dirs {
            if !dir.is_dir() {
                eprintln!("quickbar: skip watch (missing): {}", dir.display());
                continue;
            }
            // Recursive so `~/.quickbar/tools/<name>/tool.yaml` changes are picked up.
            if let Err(e) = watcher.watch(dir, RecursiveMode::Recursive) {
                eprintln!("quickbar: watch {} failed: {e}", dir.display());
                continue;
            }
            watched += 1;
        }
        if watched == 0 {
            eprintln!("quickbar: no tools directories to watch");
            return;
        }

        let mut last = Instant::now() - Duration::from_secs(10);
        while let Ok(event) = rx.recv() {
            match event {
                Ok(_) => {
                    if last.elapsed() < Duration::from_millis(300) {
                        continue;
                    }
                    last = Instant::now();
                    std::thread::sleep(Duration::from_millis(150));
                    while rx.try_recv().is_ok() {}
                    if let Err(e) = daemon.reload_registry() {
                        eprintln!("quickbar: reload after watch failed: {e}");
                        continue;
                    }
                    let _ = app.emit("tools-changed", ());
                }
                Err(e) => eprintln!("quickbar: watch error: {e}"),
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    plugins::install_default_runtime();
    core::logging::install_panic_hook();
    eprintln!(
        "quickbar: daemon boot pid={} ppid={} (Splash is spawned with setsid; quit does not stop Splash)",
        std::process::id(),
        std::os::unix::process::parent_id()
    );
    // Single instance: if a live daemon already answers on the Unix socket, exit quietly.
    if let Some(info) = daemon_reachable(400) {
        eprintln!(
            "quickbar: already running (pid {} socket {}); exiting",
            info.pid, info.socket
        );
        return;
    }
    // Drop stale runtime / socket from a dead process (never delete another live pid's file).
    if let Some(info) = read_runtime() {
        if !runtime::pid_alive(info.pid) {
            runtime::clear_socket_file(std::path::Path::new(&info.socket));
            clear_runtime();
        }
    }

    let tools_paths = ToolsPaths::resolve();
    let _ = core::ensure_extension_tools_dirs();
    // First-run / upgrade: copy missing default script tools into writable data dir.
    let _ = core::seed_from_paths(&tools_paths.builtin_dir, &tools_paths.data_dir);
    let daemon = Arc::new(Daemon::new(tools_paths));
    let initial_shortcut = status_from_prefs(&Prefs::load(), false, None);
    let state = Arc::new(AppState {
        daemon: daemon.clone(),
        shortcut: Mutex::new(ShortcutRuntime {
            registered_accel: None,
            registered_creator_accel: None,
            status: initial_shortcut.clone(),
            creator_status: GlobalShortcutStatus {
                accelerator: core::resolved_creator_shortcut(&Prefs::load()),
                display: shortcut_display(
                    core::resolved_creator_shortcut(&Prefs::load()).as_deref(),
                ),
                default: core::DEFAULT_CREATOR_SHORTCUT.into(),
                enabled: core::resolved_creator_shortcut(&Prefs::load()).is_some(),
                registered: false,
                error: None,
            },
        }),
    });

    let daemon_for_setup = daemon.clone();
    let state_for_setup = state.clone();

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init());
    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_updater::Builder::new().build())
            // Register shortcuts later in setup so a conflict cannot abort boot.
            .plugin(tauri_plugin_global_shortcut::Builder::new().build());
    }

    let app = builder
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            list_tools,
            get_tool_status,
            run_tool_action,
            list_splash_models,
            get_splash_config,
            set_splash_config,
            pick_splash_models_dir,
            pick_splash_draft_dir,
            clear_splash_draft_dir,
            clear_splash_models_dir,
            open_settings_window,
            open_wizard_window,
            close_wizard_window,
            get_wizard_status,
            set_wizard_completed,
            install_dep,
            get_tools_dirs,
            open_user_tools_dir,
            open_data_tools_dir,
            get_deps_status,
            get_doctor_report,
            get_metrics,
            get_permissions_report,
            get_audit_tail,
            open_audit_log,
            open_daemon_log,
            reset_prefs,
            export_diagnostics,
            open_data_dir,
            install_splash_dep,
            get_pi_status,
            configure_pi,
            reload_tools,
            pin_tool,
            unpin_tool,
            move_pinned_tool,
            usage_stats,
            clear_usage_stats,
            hide_panel,
            resize_panel,
            get_autostart,
            set_autostart,
            get_theme,
            set_theme,
            set_window_background,
            get_app_version,
            check_update,
            install_update,
            get_global_shortcut,
            set_global_shortcut,
            open_path,
            open_creator_window,
            close_creator_window,
            get_creator_bootstrap,
            get_creator_providers,
            get_creator_draft,
            creator_start,
            creator_cancel,
            creator_discard,
            creator_retry,
            creator_test,
            creator_install,
            get_creator_shortcut,
            set_creator_shortcut,
            resize_creator
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let app_handle = app.handle().clone();
            daemon_for_setup.set_notify(Arc::new(move || {
                let _ = app_handle.emit("tools-changed", ());
            }));

            let _ = apply_global_shortcut(app.handle(), &state_for_setup);

            let api = ipc::start(daemon_for_setup.clone()).map_err(|e| {
                eprintln!("quickbar: IPC start failed: {e}");
                e
            })?;
            eprintln!(
                "quickbar: Unix socket IPC {}  (runtime.json)",
                api.info.socket
            );
            app.manage(api);

            // Creator event bridge → frontend
            {
                let handle = app.handle().clone();
                daemon_for_setup.creator.set_event_hook(Some(std::sync::Arc::new(
                    move |ev| {
                        let _ = handle.emit("creator-event", ev);
                    },
                )));
            }

            let quit = MenuItem::with_id(app, "quit", "退出 Quickbar", true, None::<&str>)?;
            let reload = MenuItem::with_id(app, "reload", "重新加载工具", true, None::<&str>)?;
            let settings_item =
                MenuItem::with_id(app, "settings", "设置…", true, None::<&str>)?;
            let creator_item =
                MenuItem::with_id(app, "creator", "创建工具…", true, None::<&str>)?;
            let wizard_item =
                MenuItem::with_id(app, "wizard", "安装向导…", true, None::<&str>)?;
            let check_upd =
                MenuItem::with_id(app, "check-update", "检查更新", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &creator_item,
                    &settings_item,
                    &wizard_item,
                    &reload,
                    &check_upd,
                    &quit,
                ],
            )?;

            let tray_icon = Image::from_bytes(include_bytes!("../icons/tray-template.png"))
                .or_else(|_| Image::from_bytes(include_bytes!("../icons/32x32.png")))
                .expect("tray icon");

            let _tray = TrayIconBuilder::with_id("main")
                .icon_templated(tray_icon)
                .tooltip("Quickbar")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "quit" => {
                        clear_runtime_if_ours();
                        app.exit(0);
                    }
                    "reload" => {
                        if let Some(state) = app.try_state::<Arc<AppState>>() {
                            let daemon = state.daemon.clone();
                            tauri::async_runtime::spawn(async move {
                                let _ = blocking(move || daemon.reload()).await;
                            });
                        }
                    }
                    "settings" => {
                        if let Err(e) = show_settings_window(app) {
                            eprintln!("quickbar: open settings failed: {e}");
                        }
                    }
                    "creator" => {
                        if let Err(e) = show_creator_window(app) {
                            eprintln!("quickbar: open creator failed: {e}");
                        }
                    }
                    "wizard" => {
                        if let Err(e) = show_wizard_window(app) {
                            eprintln!("quickbar: open wizard failed: {e}");
                        }
                    }
                    "check-update" => {
                        #[cfg(desktop)]
                        tray_check_update(app);
                        if let Err(e) = show_settings_window(app) {
                            eprintln!("quickbar: open settings for update failed: {e}");
                        }
                        let _ = app.emit("settings-check-update", ());
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_panel(tray.app_handle());
                    }
                })
                .build(app)?;

            // Seed window underlay from prefs (follow_system → dark until webview resolves).
            let initial_bg = match Prefs::load().theme {
                Some(core::ThemePreference::Light) => "light",
                _ => "dark",
            };
            apply_windows_background(app.handle(), initial_bg);

            if let Some(panel) = app.get_webview_window("panel") {
                let panel_for_event = panel.clone();
                panel.on_window_event(move |event| {
                    if let tauri::WindowEvent::Focused(false) = event {
                        let _ = panel_for_event.hide();
                    }
                });
            }

            if let Some(settings) = app.get_webview_window("settings") {
                let settings_win = settings.clone();
                let app_for_close = app.handle().clone();
                settings.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = settings_win.hide();
                        #[cfg(target_os = "macos")]
                        {
                            let wizard_visible = app_for_close
                                .get_webview_window("wizard")
                                .and_then(|w| w.is_visible().ok())
                                .unwrap_or(false);
                            if !wizard_visible {
                                let _ = app_for_close
                                    .set_activation_policy(tauri::ActivationPolicy::Accessory);
                            }
                        }
                    }
                });
            }

            if let Some(wizard) = app.get_webview_window("wizard") {
                let wizard_win = wizard.clone();
                let app_for_close = app.handle().clone();
                wizard.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = wizard_win.hide();
                        #[cfg(target_os = "macos")]
                        {
                            let settings_visible = app_for_close
                                .get_webview_window("settings")
                                .and_then(|w| w.is_visible().ok())
                                .unwrap_or(false);
                            if !settings_visible {
                                let _ = app_for_close
                                    .set_activation_policy(tauri::ActivationPolicy::Accessory);
                            }
                        }
                    }
                });
            }

            if let Some(creator) = app.get_webview_window("creator") {
                let creator_win = creator.clone();
                let app_for_close = app.handle().clone();
                creator.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = creator_win.hide();
                        #[cfg(target_os = "macos")]
                        {
                            let settings_visible = app_for_close
                                .get_webview_window("settings")
                                .and_then(|w| w.is_visible().ok())
                                .unwrap_or(false);
                            let wizard_visible = app_for_close
                                .get_webview_window("wizard")
                                .and_then(|w| w.is_visible().ok())
                                .unwrap_or(false);
                            if !settings_visible && !wizard_visible {
                                let _ = app_for_close
                                    .set_activation_policy(tauri::ActivationPolicy::Accessory);
                            }
                        }
                    }
                });
            }

            // First-run install wizard when core deps/models are missing.
            {
                let app_auto = app.handle().clone();
                let daemon_auto = state_for_setup.daemon.clone();
                tauri::async_runtime::spawn(async move {
                    let status = blocking(move || Ok::<_, String>(daemon_auto.wizard_status())).await;
                    if let Ok(st) = status {
                        if st.should_auto_open {
                            if let Err(e) = show_wizard_window(&app_auto) {
                                eprintln!("quickbar: auto-open wizard failed: {e}");
                            }
                        }
                    }
                });
            }

            start_tools_watcher(
                app.handle().clone(),
                state_for_setup.daemon.tools_paths.watch_dirs(),
                state_for_setup.daemon.clone(),
            );

            #[cfg(desktop)]
            spawn_silent_update_check(app.handle().clone());

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building quickbar");

    app.run(|_app_handle, event| {
        if let RunEvent::Exit = event {
            clear_runtime_if_ours();
        }
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            } else {
                clear_runtime_if_ours();
            }
        }
    });
}
