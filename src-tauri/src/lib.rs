pub mod core;

use core::{
    autostart_disable, autostart_enable, autostart_status, probe_tool_status, record_usage,
    resolve_tools_dir, sort_tools, tool_icon_data_url, ActionRunner, AutostartStatus, Prefs, Tool,
    ToolRegistry, ToolRuntimeStatus, ToolScore,
};

use parking_lot::RwLock;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, State, WebviewWindow,
};

pub use core::{load_tools, run_action, ActionResult};

struct AppState {
    registry: RwLock<ToolRegistry>,
    runner: ActionRunner,
    tools_dir: PathBuf,
}

#[derive(Clone, Serialize)]
struct ToolView {
    id: String,
    name: String,
    icon: Option<String>,
    /// `data:` URL for panel `<img>` (resolved from tools/ icon file).
    #[serde(skip_serializing_if = "Option::is_none")]
    icon_url: Option<String>,
    #[serde(rename = "type")]
    tool_type: String,
    actions: Vec<ActionView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    models: Vec<core::ModelListing>,
    status: ToolRuntimeStatus,
    busy: bool,
    pinned: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pin_index: Option<usize>,
    usage_score: f64,
}

#[derive(Clone, Serialize)]
struct ActionView {
    id: String,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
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

fn build_tool_views(state: &AppState) -> Vec<ToolView> {
    let prefs = Prefs::load();
    let reg = state.registry.read();
    let mut tools = reg.tools.clone();
    let tools_dir = state.tools_dir.clone();
    let statuses: Vec<ToolRuntimeStatus> = tools.iter().map(probe_tool_status).collect();
    sort_tools(&mut tools, &prefs, &statuses);
    tools
        .iter()
        .map(|t| {
            let status = statuses
                .iter()
                .find(|s| s.tool_id == t.id)
                .cloned()
                .unwrap_or_else(|| probe_tool_status(t));
            tool_view(t, state.runner.is_busy(&t.id), &prefs, status, &tools_dir)
        })
        .collect()
}

#[tauri::command]
async fn list_tools(state: State<'_, Arc<AppState>>) -> Result<Vec<ToolView>, String> {
    let state = state.inner().clone();
    blocking(move || Ok(build_tool_views(&state))).await
}

#[tauri::command]
async fn get_tool_status(
    state: State<'_, Arc<AppState>>,
    tool_id: Option<String>,
) -> Result<Vec<ToolRuntimeStatus>, String> {
    let state = state.inner().clone();
    blocking(move || {
        let reg = state.registry.read();
        let tools: Vec<Tool> = match tool_id {
            Some(id) => {
                let t = reg
                    .get(&id)
                    .ok_or_else(|| format!("tool not found: {id}"))?;
                vec![t.clone()]
            }
            None => reg.tools.clone(),
        };
        drop(reg);
        Ok(tools.iter().map(probe_tool_status).collect())
    })
    .await
}

#[tauri::command]
async fn run_tool_action(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
    action_id: String,
    model: Option<String>,
) -> Result<ActionResult, String> {
    let state = state.inner().clone();
    // Splash start/switch can block for minutes — must not run on the UI thread.
    blocking(move || {
        let tool = {
            let reg = state.registry.read();
            reg.get(&tool_id)
                .cloned()
                .ok_or_else(|| format!("tool not found: {tool_id}"))?
        };
        // Every click counts toward usage (success or failure).
        record_usage(&tool_id, &action_id);
        state
            .runner
            .run(&tool, &action_id, model.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
async fn pin_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
) -> Result<Vec<ToolView>, String> {
    let state = state.inner().clone();
    blocking(move || {
        let mut prefs = Prefs::load();
        if state.registry.read().get(&tool_id).is_none() {
            return Err(format!("tool not found: {tool_id}"));
        }
        prefs.pin(&tool_id);
        prefs.save().map_err(|e| e.to_string())?;
        Ok(build_tool_views(&state))
    })
    .await
}

#[tauri::command]
async fn unpin_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
) -> Result<Vec<ToolView>, String> {
    let state = state.inner().clone();
    blocking(move || {
        let mut prefs = Prefs::load();
        prefs.unpin(&tool_id);
        prefs.save().map_err(|e| e.to_string())?;
        Ok(build_tool_views(&state))
    })
    .await
}

#[tauri::command]
async fn move_pinned_tool(
    state: State<'_, Arc<AppState>>,
    tool_id: String,
    direction: String,
) -> Result<Vec<ToolView>, String> {
    let state = state.inner().clone();
    blocking(move || {
        let delta = match direction.as_str() {
            "up" => -1,
            "down" => 1,
            other => return Err(format!("direction must be up|down, got {other}")),
        };
        let mut prefs = Prefs::load();
        prefs.move_pin(&tool_id, delta).map_err(|e| e.to_string())?;
        prefs.save().map_err(|e| e.to_string())?;
        Ok(build_tool_views(&state))
    })
    .await
}

#[tauri::command]
async fn usage_stats() -> Result<Vec<ToolScore>, String> {
    blocking(move || {
        let prefs = Prefs::load();
        // Include every tool id that appears in pins or usage.
        let mut ids: Vec<String> = prefs.pinned.clone();
        for e in &prefs.usage {
            if !ids.iter().any(|id| id == &e.tool) {
                ids.push(e.tool.clone());
            }
        }
        Ok(prefs.scores_summary(&ids))
    })
    .await
}

#[tauri::command]
async fn clear_usage_stats() -> Result<(), String> {
    blocking(move || {
        let mut prefs = Prefs::load();
        prefs.clear_usage();
        prefs.save().map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
async fn hide_panel(app: AppHandle) -> Result<(), String> {
    if let Some(panel) = app.get_webview_window("panel") {
        let _ = panel.hide();
    }
    Ok(())
}

#[tauri::command]
async fn get_autostart() -> Result<AutostartStatus, String> {
    blocking(move || autostart_status().map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn set_autostart(enabled: bool) -> Result<AutostartStatus, String> {
    blocking(move || {
        if enabled {
            autostart_enable().map_err(|e| e.to_string())?;
        } else {
            autostart_disable().map_err(|e| e.to_string())?;
        }
        autostart_status().map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
async fn list_splash_models(
    state: State<'_, Arc<AppState>>,
    tool_id: Option<String>,
) -> Result<Vec<core::ModelListing>, String> {
    let state = state.inner().clone();
    blocking(move || {
        let id = tool_id.unwrap_or_else(|| "splash".into());
        let reg = state.registry.read();
        let tool = reg
            .get(&id)
            .ok_or_else(|| format!("tool not found: {id}"))?
            .clone();
        drop(reg);
        if !core::splash::is_splash_tool(&tool) {
            return Err(format!("tool `{id}` is not splash"));
        }
        core::splash::list_models(&tool).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
async fn reload_tools(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<ToolView>, String> {
    let state = state.inner().clone();
    let views = blocking(move || {
        reload_registry(&state)?;
        Ok(build_tool_views(&state))
    })
    .await?;
    let _ = app.emit("tools-changed", ());
    Ok(views)
}

fn tool_view(
    tool: &Tool,
    busy: bool,
    prefs: &Prefs,
    status: ToolRuntimeStatus,
    tools_dir: &std::path::Path,
) -> ToolView {
    let mut actions: Vec<ActionView> = tool
        .actions
        .iter()
        .map(|a| ActionView {
            id: a.id.clone(),
            label: a.label.clone(),
            model: a.model.clone(),
        })
        .collect();

    let models = if core::splash::is_splash_tool(tool) {
        core::splash::list_models(tool).unwrap_or_default()
    } else {
        Vec::new()
    };

    if core::splash::is_splash_tool(tool) {
        // Ensure stop is present; start is done via model buttons.
        if !actions.iter().any(|a| a.id == "stop") {
            actions.push(ActionView {
                id: "stop".into(),
                label: "停止".into(),
                model: None,
            });
        }
    }

    ToolView {
        id: tool.id.clone(),
        name: tool.name.clone(),
        icon: tool.icon.clone(),
        icon_url: tool_icon_data_url(tool, tools_dir),
        tool_type: match tool.tool_type {
            core::ToolType::Command => "command",
            core::ToolType::App => "app",
            core::ToolType::Url => "url",
            core::ToolType::Builtin => "builtin",
            core::ToolType::Unknown => "unknown",
        }
        .into(),
        actions,
        models,
        status,
        busy,
        pinned: prefs.is_pinned(&tool.id),
        pin_index: prefs.pin_index(&tool.id),
        usage_score: prefs.score_for(&tool.id),
    }
}

fn reload_registry(state: &AppState) -> Result<(), String> {
    let reg = load_tools(&state.tools_dir).map_err(|e| e.to_string())?;
    *state.registry.write() = reg;
    Ok(())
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
    // Prefer tray icon position when available; otherwise top-right of primary display.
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

fn start_tools_watcher(app: AppHandle, tools_dir: PathBuf, state: Arc<AppState>) {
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

        if let Err(e) = watcher.watch(&tools_dir, RecursiveMode::NonRecursive) {
            eprintln!("quickbar: watch {} failed: {e}", tools_dir.display());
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
                    // debounce burst
                    std::thread::sleep(Duration::from_millis(150));
                    while rx.try_recv().is_ok() {}
                    if let Err(e) = reload_registry(&state) {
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
    let tools_dir = resolve_tools_dir();
    let registry = load_tools(&tools_dir).unwrap_or_else(|e| {
        eprintln!(
            "quickbar: failed to load tools from {}: {e}",
            tools_dir.display()
        );
        ToolRegistry {
            tools: vec![],
            tools_dir: tools_dir.clone(),
        }
    });

    let state = Arc::new(AppState {
        registry: RwLock::new(registry),
        runner: ActionRunner::new(),
        tools_dir: tools_dir.clone(),
    });

    let state_for_setup = state.clone();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            list_tools,
            get_tool_status,
            run_tool_action,
            list_splash_models,
            reload_tools,
            pin_tool,
            unpin_tool,
            move_pinned_tool,
            usage_stats,
            clear_usage_stats,
            hide_panel,
            get_autostart,
            set_autostart
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let quit = MenuItem::with_id(app, "quit", "退出 Quickbar", true, None::<&str>)?;
            let reload = MenuItem::with_id(app, "reload", "重新加载工具", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&reload, &quit])?;

            // macOS menu-bar template: 18×18 pt PNG (see scripts/gen_icons.py).
            // Oversized canvases (e.g. 44×44) render too tall and sit high in the bar.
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
                        app.exit(0);
                    }
                    "reload" => {
                        if let Some(state) = app.try_state::<Arc<AppState>>() {
                            let state = state.inner().clone();
                            let app = app.clone();
                            tauri::async_runtime::spawn(async move {
                                match blocking(move || reload_registry(&state)).await {
                                    Ok(()) => {
                                        let _ = app.emit("tools-changed", ());
                                    }
                                    Err(e) => eprintln!("quickbar: reload failed: {e}"),
                                }
                            });
                        }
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

            // Hide panel when it loses focus.
            if let Some(panel) = app.get_webview_window("panel") {
                let panel_for_event = panel.clone();
                panel.on_window_event(move |event| {
                    if let tauri::WindowEvent::Focused(false) = event {
                        let _ = panel_for_event.hide();
                    }
                });
            }

            start_tools_watcher(
                app.handle().clone(),
                state_for_setup.tools_dir.clone(),
                state_for_setup.clone(),
            );

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building quickbar");

    app.run(|_app_handle, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            // Keep running as tray app when the panel hides/closes.
            // Explicit quit (menu → app.exit) passes Some(code).
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });
}
