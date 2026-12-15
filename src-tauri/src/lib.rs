pub mod core;

use core::{
    clear_runtime, clear_runtime_if_ours, daemon_reachable, ipc, read_runtime, resolve_tools_dir,
    runtime, ActionResult, AutostartStatus, Daemon, ToolRuntimeStatus, ToolScore, ToolView,
};

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use serde::Serialize;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, State, WebviewWindow,
};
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

struct AppState {
    daemon: Arc<Daemon>,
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
) -> Result<ActionResult, String> {
    let daemon = state.daemon.clone();
    blocking(move || daemon.run(&tool_id, &action_id, model.as_deref())).await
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

fn start_tools_watcher(app: AppHandle, tools_dir: PathBuf, daemon: Arc<Daemon>) {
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

    let tools_dir = resolve_tools_dir();
    let daemon = Arc::new(Daemon::new(tools_dir.clone()));
    let state = Arc::new(AppState {
        daemon: daemon.clone(),
    });

    let daemon_for_setup = daemon.clone();
    let state_for_setup = state.clone();

    let mut builder = tauri::Builder::default().plugin(tauri_plugin_shell::init());
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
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
            reload_tools,
            pin_tool,
            unpin_tool,
            move_pinned_tool,
            usage_stats,
            clear_usage_stats,
            hide_panel,
            get_autostart,
            set_autostart,
            get_app_version,
            check_update,
            install_update
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let app_handle = app.handle().clone();
            daemon_for_setup.set_notify(Arc::new(move || {
                let _ = app_handle.emit("tools-changed", ());
            }));

            let api = ipc::start(daemon_for_setup.clone()).map_err(|e| {
                eprintln!("quickbar: IPC start failed: {e}");
                e
            })?;
            eprintln!(
                "quickbar: Unix socket IPC {}  (runtime.json)",
                api.info.socket
            );
            app.manage(api);

            let quit = MenuItem::with_id(app, "quit", "退出 Quickbar", true, None::<&str>)?;
            let reload = MenuItem::with_id(app, "reload", "重新加载工具", true, None::<&str>)?;
            let check_upd =
                MenuItem::with_id(app, "check-update", "检查更新", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&reload, &check_upd, &quit])?;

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
                    "check-update" => {
                        #[cfg(desktop)]
                        tray_check_update(app);
                        let _ = app.emit("panel-shown", ());
                        if let Some(panel) = app.get_webview_window("panel") {
                            position_panel_near_tray(app, &panel);
                            let _ = panel.show();
                            let _ = panel.set_focus();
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
                state_for_setup.daemon.tools_dir.clone(),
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
