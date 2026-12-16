pub mod core;
pub mod plugins;
pub mod commands;

use core::{
    clear_runtime, clear_runtime_if_ours, daemon_reachable, ipc, read_runtime, ToolsPaths,
    runtime, Daemon, Prefs, DEFAULT_GLOBAL_SHORTCUT,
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
    AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, WebviewWindow,
};

/// Match CSS `--bg` so window/webview growth never flashes the wrong underlay.
const WINDOW_BG_DARK: Color = Color(0x15, 0x17, 0x1c, 0xff);
const WINDOW_BG_LIGHT: Color = Color(0xf5, 0xf6, 0xf8, 0xff);
/// Transparent underlay for Spotlight vibrancy (macOS).
const WINDOW_BG_CLEAR: Color = Color(0x00, 0x00, 0x00, 0x00);

pub(crate) fn window_bg_for_resolved(resolved: &str) -> Color {
    if resolved.eq_ignore_ascii_case("light") {
        WINDOW_BG_LIGHT
    } else {
        WINDOW_BG_DARK
    }
}

fn spotlight_theme_hint() -> &'static str {
    match Prefs::load().theme {
        Some(core::ThemePreference::Light) => "light",
        Some(core::ThemePreference::Dark) => "dark",
        _ => "follow",
    }
}

/// Apply macOS vibrancy to Spotlight; soft-fail elsewhere / on error.
pub(crate) fn apply_spotlight_vibrancy(win: &WebviewWindow, resolved: &str) {
    let _ = win.set_background_color(Some(WINDOW_BG_CLEAR));
    #[cfg(target_os = "macos")]
    {
        use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial, NSVisualEffectState};
        // light/dark come from webview; "follow" uses Hud until theme sync.
        let material = if resolved.eq_ignore_ascii_case("light") {
            NSVisualEffectMaterial::Popover
        } else {
            NSVisualEffectMaterial::HudWindow
        };
        if let Err(e) = apply_vibrancy(
            win,
            material,
            Some(NSVisualEffectState::Active),
            Some(18.0),
        ) {
            eprintln!("quickbar: spotlight vibrancy failed: {e}");
            // Fall back to solid underlay so resize never flashes white.
            let solid = if resolved.eq_ignore_ascii_case("light") {
                "light"
            } else {
                "dark"
            };
            let _ = win.set_background_color(Some(window_bg_for_resolved(solid)));
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let solid = if resolved.eq_ignore_ascii_case("light") {
            "light"
        } else {
            "dark"
        };
        let _ = win.set_background_color(Some(window_bg_for_resolved(solid)));
    }
}

pub(crate) fn apply_windows_background(app: &AppHandle, resolved: &str) {
    let color = window_bg_for_resolved(resolved);
    if let Some(win) = app.get_webview_window("spotlight") {
        apply_spotlight_vibrancy(&win, resolved);
    }
    for label in ["settings", "wizard"] {
        if let Some(win) = app.get_webview_window(label) {
            if let Err(e) = win.set_background_color(Some(color)) {
                eprintln!("quickbar: {label} set_background_color failed: {e}");
            }
        }
    }
}
pub use core::{load_tools, run_action};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateCheckResult {
    pub available: bool,
    pub current_version: String,
    pub version: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DirPickResult {
    /// None when the user cancelled the dialog.
    pub cancelled: bool,
    pub config: Option<core::SplashConfigView>,
    pub models_count: Option<usize>,
    pub models_error: Option<String>,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GlobalShortcutStatus {
    /// Accelerator currently intended (None = disabled).
    pub accelerator: Option<String>,
    /// Human-readable label for settings UI.
    pub display: String,
    pub default: String,
    pub enabled: bool,
    pub registered: bool,
    pub error: Option<String>,
}

pub(crate) struct ShortcutRuntime {
    /// Last accelerator successfully registered with the OS (if any).
    pub registered_accel: Option<String>,
    pub registered_creator_accel: Option<String>,
    pub status: GlobalShortcutStatus,
    pub creator_status: GlobalShortcutStatus,
}

pub(crate) struct AppState {
    pub daemon: Arc<Daemon>,
    pub shortcut: Mutex<ShortcutRuntime>,
}

pub(crate) fn shortcut_display(accel: Option<&str>) -> String {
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

pub(crate) fn status_from_prefs(prefs: &Prefs, registered: bool, error: Option<String>) -> GlobalShortcutStatus {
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
pub(crate) async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("background task failed: {e}"))?
}

/// Toggle the Spotlight window (primary UI). Emits `spotlight-shown` when opening.
pub(crate) fn toggle_spotlight(app: &AppHandle) {
    show_spotlight(app, None);
}

/// Show Spotlight centered on the cursor's monitor. Optional tab: `tools` | `create` | `history`.
pub(crate) fn show_spotlight(app: &AppHandle, tab: Option<&str>) {
    let Some(win) = app.get_webview_window("spotlight") else {
        return;
    };
    let visible = win.is_visible().unwrap_or(false);
    if visible && tab.is_none() {
        let _ = win.hide();
        return;
    }
    center_spotlight_on_cursor_monitor(app, &win);
    apply_spotlight_vibrancy(&win, spotlight_theme_hint());
    let _ = win.show();
    let _ = win.set_focus();
    let _ = app.emit("spotlight-shown", ());
    // Compat for older frontend listeners.
    let _ = app.emit("panel-shown", ());
    if let Some(tab) = tab {
        let _ = app.emit("spotlight-open-tab", tab);
    }
}

/// Open Spotlight on a specific tab (does not toggle closed).
pub(crate) fn open_spotlight_tab(app: &AppHandle, tab: &str) {
    let Some(win) = app.get_webview_window("spotlight") else {
        return;
    };
    center_spotlight_on_cursor_monitor(app, &win);
    apply_spotlight_vibrancy(&win, spotlight_theme_hint());
    let _ = win.show();
    let _ = win.set_focus();
    let _ = app.emit("spotlight-shown", ());
    let _ = app.emit("panel-shown", ());
    let _ = app.emit("spotlight-open-tab", tab);
}

pub(crate) fn center_spotlight_on_cursor_monitor(app: &AppHandle, win: &WebviewWindow) {
    let scale = win.scale_factor().unwrap_or(1.0);
    let size = win.outer_size().ok();
    let Some(size) = size else {
        return;
    };

    // Prefer monitor under cursor (multi-display); fall back to current / primary.
    let monitor = win
        .cursor_position()
        .ok()
        .and_then(|pos| {
            app.available_monitors()
                .ok()
                .into_iter()
                .flatten()
                .find(|m| {
                    let mp = m.position();
                    let ms = m.size();
                    let x = pos.x as i32;
                    let y = pos.y as i32;
                    x >= mp.x
                        && y >= mp.y
                        && x < mp.x + ms.width as i32
                        && y < mp.y + ms.height as i32
                })
        })
        .or_else(|| win.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());

    let Some(monitor) = monitor else {
        return;
    };
    let mp = monitor.position();
    let ms = monitor.size();
    let max_h = ((ms.height as f64 / scale) * 0.70).round() as u32;
    let h = size.height.min((max_h as f64 * scale).round() as u32);
    if h > 0 && h != size.height {
        let _ = win.set_size(tauri::Size::Physical(tauri::PhysicalSize {
            width: size.width,
            height: h,
        }));
    }
    let outer = win.outer_size().unwrap_or(size);
    let x = mp.x + (ms.width as i32 - outer.width as i32) / 2;
    let y = mp.y + (ms.height as i32 - outer.height as i32) / 3;
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

/// Legacy name used by hotkey / tray callers.
pub(crate) fn toggle_panel(app: &AppHandle) {
    toggle_spotlight(app);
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
            commands::list_tools,
            commands::search_tools,
            commands::suggest_tools,
            commands::suggest_cancel,
            commands::get_ai_suggestions,
            commands::set_ai_suggestions,
            commands::suggestion_status,
            commands::get_tool_status,
            commands::run_tool_action,
            commands::list_splash_models,
            commands::get_splash_config,
            commands::set_splash_config,
            commands::pick_splash_models_dir,
            commands::pick_splash_draft_dir,
            commands::clear_splash_draft_dir,
            commands::clear_splash_models_dir,
            commands::open_settings_window,
            commands::open_wizard_window,
            commands::close_wizard_window,
            commands::get_wizard_status,
            commands::set_wizard_completed,
            commands::install_dep,
            commands::get_tools_dirs,
            commands::open_user_tools_dir,
            commands::open_data_tools_dir,
            commands::get_deps_status,
            commands::get_doctor_report,
            commands::get_metrics,
            commands::get_permissions_report,
            commands::get_audit_tail,
            commands::open_audit_log,
            commands::open_daemon_log,
            commands::reset_prefs,
            commands::export_diagnostics,
            commands::open_data_dir,
            commands::install_splash_dep,
            commands::get_pi_status,
            commands::configure_pi,
            commands::reload_tools,
            commands::pin_tool,
            commands::unpin_tool,
            commands::move_pinned_tool,
            commands::usage_stats,
            commands::clear_usage_stats,
            commands::hide_panel,
            commands::resize_panel,
            commands::open_spotlight_tab,
            commands::get_autostart,
            commands::set_autostart,
            commands::get_theme,
            commands::set_theme,
            commands::set_window_background,
            commands::get_app_version,
            commands::check_update,
            commands::install_update,
            commands::get_global_shortcut,
            commands::set_global_shortcut,
            commands::open_path,
            commands::open_creator_window,
            commands::close_creator_window,
            commands::get_creator_bootstrap,
            commands::get_creator_providers,
            commands::get_creator_draft,
            commands::creator_start,
            commands::creator_cancel,
            commands::creator_discard,
            commands::creator_retry,
            commands::creator_test,
            commands::creator_install,
            commands::get_creator_shortcut,
            commands::set_creator_shortcut,
            commands::resize_creator
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let app_handle = app.handle().clone();
            daemon_for_setup.set_notify(Arc::new(move || {
                let _ = app_handle.emit("tools-changed", ());
            }));

            let _ = commands::hotkey::apply_global_shortcut(app.handle(), &state_for_setup);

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

            let open_item =
                MenuItem::with_id(app, "open", "打开 Quickbar", true, None::<&str>)?;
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
                    &open_item,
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
                    "open" => {
                        open_spotlight_tab(app, "tools");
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
                        if let Err(e) = commands::windows::show_settings_window(app) {
                            eprintln!("quickbar: open settings failed: {e}");
                        }
                    }
                    "creator" => {
                        open_spotlight_tab(app, "create");
                    }
                    "wizard" => {
                        if let Err(e) = commands::windows::show_wizard_window(app) {
                            eprintln!("quickbar: open wizard failed: {e}");
                        }
                    }
                    "check-update" => {
                        #[cfg(desktop)]
                        commands::update::tray_check_update(app);
                        if let Err(e) = commands::windows::show_settings_window(app) {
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
                        toggle_spotlight(tray.app_handle());
                    }
                })
                .build(app)?;

            // Seed window underlay from prefs (follow_system → dark until webview resolves).
            let initial_bg = match Prefs::load().theme {
                Some(core::ThemePreference::Light) => "light",
                _ => "dark",
            };
            apply_windows_background(app.handle(), initial_bg);

            if let Some(spotlight) = app.get_webview_window("spotlight") {
                let win = spotlight.clone();
                spotlight.on_window_event(move |event| {
                    if let tauri::WindowEvent::Focused(false) = event {
                        // Blur hides UI; creator jobs keep running in the daemon.
                        let _ = win.hide();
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

            // First-run install wizard when core deps/models are missing.
            {
                let app_auto = app.handle().clone();
                let daemon_auto = state_for_setup.daemon.clone();
                tauri::async_runtime::spawn(async move {
                    let status = blocking(move || Ok::<_, String>(daemon_auto.wizard_status())).await;
                    if let Ok(st) = status {
                        if st.should_auto_open {
                            if let Err(e) = commands::windows::show_wizard_window(&app_auto) {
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
            commands::update::spawn_silent_update_check(app.handle().clone());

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
