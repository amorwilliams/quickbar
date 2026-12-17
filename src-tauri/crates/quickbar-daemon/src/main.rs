//! Headless Quickbar daemon (Unix socket IPC, no Tauri).
use quickbar_core::core::{
    clear_runtime, clear_runtime_if_ours, daemon_reachable, ipc, read_runtime, runtime,
    seed_from_paths, watcher, Daemon, ToolsPaths,
};
use quickbar_core::plugins;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

static SIGNALED: AtomicBool = AtomicBool::new(false);

fn main() {
    let mut args = std::env::args().skip(1);
    if matches!(args.next().as_deref(), Some("--version") | Some("-V")) {
        println!("quickbar-daemon {}", env!("CARGO_PKG_VERSION"));
        println!("quickbar-core {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    plugins::install_default_runtime();
    quickbar_core::core::logging::install_panic_hook();
    eprintln!(
        "quickbar-daemon: boot pid={} ppid={}",
        std::process::id(),
        std::os::unix::process::parent_id()
    );

    if let Some(info) = daemon_reachable(400) {
        eprintln!(
            "quickbar-daemon: already running (pid {} socket {}); exiting",
            info.pid, info.socket
        );
        return;
    }

    if let Some(info) = read_runtime() {
        if !runtime::pid_alive(info.pid) {
            runtime::clear_socket_file(std::path::Path::new(&info.socket));
            clear_runtime();
        }
    }

    let tools_paths = ToolsPaths::resolve();
    let _ = quickbar_core::core::ensure_extension_tools_dirs();
    let _ = seed_from_paths(&tools_paths.builtin_dir, &tools_paths.data_dir);
    let watch_dirs = tools_paths.watch_dirs();
    let daemon = Arc::new(Daemon::new(tools_paths));
    daemon.schedule_semantic_warmup();
    let _watcher = watcher::spawn_tools_watcher(daemon.clone(), watch_dirs);

    let server = match ipc::start(daemon.clone()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("quickbar-daemon: IPC start failed: {e}");
            std::process::exit(1);
        }
    };
    eprintln!(
        "quickbar-daemon: Unix socket IPC {}  (runtime.json)",
        server.info.socket
    );

    install_signal_handlers();

    while !SIGNALED.load(Ordering::SeqCst) && !daemon.is_shutdown_requested() {
        std::thread::sleep(Duration::from_millis(200));
    }

    eprintln!("quickbar-daemon: shutting down");
    server.request_stop();
    drop(server);
    clear_runtime_if_ours();
}

fn install_signal_handlers() {
    unsafe {
        libc::signal(libc::SIGTERM, handle_signal as *const () as usize);
        libc::signal(libc::SIGINT, handle_signal as *const () as usize);
    }
}

extern "C" fn handle_signal(_sig: libc::c_int) {
    SIGNALED.store(true, Ordering::SeqCst);
}
