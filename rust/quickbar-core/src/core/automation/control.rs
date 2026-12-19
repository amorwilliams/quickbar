//! In-process cancel / timeout / child-process control for automation runs.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Live flags and child pid for one in-flight run.
struct LiveRun {
    cancel: Arc<AtomicBool>,
    timeout: Arc<AtomicBool>,
    child_pid: Option<u32>,
}

fn live_map() -> &'static Mutex<HashMap<String, LiveRun>> {
    static MAP: std::sync::OnceLock<Mutex<HashMap<String, LiveRun>>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Flags observed by the executor while a run is active.
#[derive(Clone)]
pub struct RunControl {
    pub run_id: String,
    pub cancel: Arc<AtomicBool>,
    pub timeout: Arc<AtomicBool>,
}

impl RunControl {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn timed_out(&self) -> bool {
        self.timeout.load(Ordering::SeqCst)
    }

    pub fn abort_reason(&self) -> Option<AbortReason> {
        if self.cancelled() {
            Some(AbortReason::Cancelled)
        } else if self.timed_out() {
            Some(AbortReason::TimedOut)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbortReason {
    Cancelled,
    TimedOut,
}

/// Register a live run. Reuses existing flags if the same `runId` is already mapped.
pub fn register_run(run_id: &str) -> RunControl {
    let mut map = live_map().lock();
    if let Some(live) = map.get(run_id) {
        return RunControl {
            run_id: run_id.to_string(),
            cancel: live.cancel.clone(),
            timeout: live.timeout.clone(),
        };
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let timeout = Arc::new(AtomicBool::new(false));
    map.insert(
        run_id.to_string(),
        LiveRun {
            cancel: cancel.clone(),
            timeout: timeout.clone(),
            child_pid: None,
        },
    );
    RunControl {
        run_id: run_id.to_string(),
        cancel,
        timeout,
    }
}

pub fn register_cancel_flag(run_id: &str) -> Arc<AtomicBool> {
    register_run(run_id).cancel
}

pub fn request_cancel_run(run_id: &str) -> bool {
    if let Some(live) = live_map().lock().get(run_id) {
        live.cancel.store(true, Ordering::SeqCst);
        true
    } else {
        false
    }
}

pub fn request_timeout_run(run_id: &str) -> bool {
    if let Some(live) = live_map().lock().get(run_id) {
        live.timeout.store(true, Ordering::SeqCst);
        true
    } else {
        false
    }
}

pub fn clear_run(run_id: &str) {
    live_map().lock().remove(run_id);
}

pub fn clear_cancel_flag(run_id: &str) {
    clear_run(run_id);
}

pub fn set_child_pid(run_id: &str, pid: u32) {
    if let Some(live) = live_map().lock().get_mut(run_id) {
        live.child_pid = Some(pid);
    }
}

pub fn clear_child_pid(run_id: &str) {
    if let Some(live) = live_map().lock().get_mut(run_id) {
        live.child_pid = None;
    }
}

fn child_pid(run_id: &str) -> Option<u32> {
    live_map()
        .lock()
        .get(run_id)
        .and_then(|live| live.child_pid)
}

/// Terminate the agent child (and its process group) if one is running.
pub fn kill_child(run_id: &str) {
    if let Some(pid) = child_pid(run_id) {
        terminate_pid(pid);
    }
}

fn terminate_pid(pid: u32) {
    let pid_i = pid as i32;
    unsafe {
        // Negative pid targets the process group created at spawn.
        let _ = libc::kill(-pid_i, libc::SIGTERM);
        let _ = libc::kill(pid_i, libc::SIGTERM);
    }
    std::thread::sleep(Duration::from_millis(80));
    unsafe {
        let _ = libc::kill(-pid_i, libc::SIGKILL);
        let _ = libc::kill(pid_i, libc::SIGKILL);
    }
}

/// Watchdog that flips the timeout flag and kills the child after `timeout`.
pub fn start_timeout_watch(run_id: &str, timeout: Duration) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_t = stop.clone();
    let run_id = run_id.to_string();
    std::thread::Builder::new()
        .name("quickbar-auto-timeout".into())
        .spawn(move || {
            let deadline = Instant::now() + timeout;
            while Instant::now() < deadline {
                if stop_t.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            if stop_t.load(Ordering::SeqCst) {
                return;
            }
            request_timeout_run(&run_id);
            kill_child(&run_id);
        })
        .ok();
    stop
}

/// Sleep in short slices, returning as soon as cancel or timeout fires.
pub fn wait_interruptible(control: &RunControl, delay: Duration) -> Option<AbortReason> {
    let slice = Duration::from_millis(20);
    let mut left = delay;
    while !left.is_zero() {
        if let Some(reason) = control.abort_reason() {
            return Some(reason);
        }
        let step = left.min(slice);
        std::thread::sleep(step);
        left = left.saturating_sub(step);
    }
    control.abort_reason()
}

/// Spawn `cmd`, poll until exit / cancel / timeout, and collect stdio.
pub fn output_interruptible(mut cmd: Command, control: &RunControl) -> Result<Output, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| format!("pi spawn: {e}"))?;
    set_child_pid(&control.run_id, child.id());
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_h = std::thread::spawn(move || read_pipe(stdout));
    let stderr_h = std::thread::spawn(move || read_pipe(stderr));

    let status = loop {
        if let Some(reason) = control.abort_reason() {
            let _ = child.kill();
            terminate_pid(child.id());
            let _ = child.wait();
            clear_child_pid(&control.run_id);
            let _ = stdout_h.join();
            let _ = stderr_h.join();
            return Err(match reason {
                AbortReason::Cancelled => "cancelled".into(),
                AbortReason::TimedOut => "timed out".into(),
            });
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
            Err(e) => {
                clear_child_pid(&control.run_id);
                let _ = stdout_h.join();
                let _ = stderr_h.join();
                return Err(format!("pi wait: {e}"));
            }
        }
    };
    clear_child_pid(&control.run_id);
    let stdout = stdout_h.join().unwrap_or_default();
    let stderr = stderr_h.join().unwrap_or_default();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn read_pipe(pipe: Option<impl std::io::Read>) -> Vec<u8> {
    let Some(mut pipe) = pipe else {
        return Vec::new();
    };
    let mut buf = Vec::new();
    let _ = std::io::Read::read_to_end(&mut pipe, &mut buf);
    buf
}

/// Read a fixture path without blocking cancel / timeout. Regular files return immediately.
pub fn read_file_interruptible(path: &str, control: &RunControl) -> Result<String, String> {
    let path = path.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(std::fs::read_to_string(&path));
    });
    loop {
        if let Some(reason) = control.abort_reason() {
            return Err(match reason {
                AbortReason::Cancelled => "cancelled".into(),
                AbortReason::TimedOut => "timed out".into(),
            });
        }
        match rx.recv_timeout(Duration::from_millis(30)) {
            Ok(Ok(text)) => return Ok(text),
            Ok(Err(e)) => return Err(format!("read QUICKBAR_PI_CHAT_FIXTURE: {e}")),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err("read QUICKBAR_PI_CHAT_FIXTURE: reader disconnected".into());
            }
        }
    }
}
