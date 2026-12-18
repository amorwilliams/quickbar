//! Headless Quickbar daemon (Unix socket IPC).
use quickbar_core::core::{
    clear_runtime, clear_runtime_if_ours, daemon_reachable, ipc, read_runtime, runtime,
    seed_from_paths, watcher, Daemon, ToolsPaths,
};
use quickbar_core::plugins;
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

static SIGNALED: AtomicBool = AtomicBool::new(false);

fn acquire_instance_lock() -> Result<std::fs::File, String> {
    let dir = quickbar_core::core::resolve_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("create data dir {}: {e}", dir.display()))?;
    let path = dir.join("daemon.lock");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|e| format!("open {}: {e}", path.display()))?;
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        return Err(format!("another daemon holds {}", path.display()));
    }
    Ok(file)
}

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

    // Hold an exclusive lock for the daemon lifetime so concurrent launches
    // can never replace the socket and leave orphaned daemons behind.
    let _instance_lock = match acquire_instance_lock() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("quickbar-daemon: {e}; exiting");
            return;
        }
    };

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
    daemon.schedule_model_discover();
    daemon.schedule_engine_probe();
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

    let sched_stop = Arc::new(AtomicBool::new(false));
    let _scheduler = quickbar_core::core::automation::spawn_scheduler(
        daemon.clone(),
        sched_stop.clone(),
    );
    eprintln!("quickbar-daemon: automation scheduler started");

    install_signal_handlers();

    let mut ticks: u64 = 0;
    while !SIGNALED.load(Ordering::SeqCst) && !daemon.is_shutdown_requested() {
        std::thread::sleep(Duration::from_millis(200));
        ticks = ticks.wrapping_add(1);
        // Every ~2s, compare this binary to the host app Info.plist. When the
        // app was updated in-place, exit so the app relaunches a matching daemon.
        if ticks % 10 == 0 {
            if let Some((plist, bundle_ver)) =
                quickbar_core::core::bundle_mismatch_for_current_exe(env!("CARGO_PKG_VERSION"))
            {
                eprintln!(
                    "quickbar-daemon: bundle version {} at {} != daemon {}; exiting for relaunch",
                    bundle_ver,
                    plist.display(),
                    env!("CARGO_PKG_VERSION")
                );
                daemon.request_shutdown();
                break;
            }
        }
    }

    eprintln!("quickbar-daemon: shutting down");
    sched_stop.store(true, Ordering::SeqCst);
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
