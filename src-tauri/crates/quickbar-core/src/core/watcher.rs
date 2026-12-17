//! Filesystem watcher for tool YAML directories.
use crate::core::daemon::Daemon;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Watch `dirs` recursively; debounce ~300ms then reload registry + emit tools-changed.
pub fn spawn_tools_watcher(daemon: Arc<Daemon>, dirs: Vec<PathBuf>) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("quickbar-tools-watch".into())
        .spawn(move || {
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
            for dir in &dirs {
                if !dir.is_dir() {
                    eprintln!("quickbar: skip watch (missing): {}", dir.display());
                    continue;
                }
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
                        daemon.emit_tools_changed();
                    }
                    Err(e) => eprintln!("quickbar: watch error: {e}"),
                }
            }
        })
        .expect("spawn tools watcher")
}
