//! Bounded process helpers for agent probe / model discovery.
//!
//! Daemon IPC must not hang on slow or missing CLI tools. Callers use these
//! helpers so probe / `list-models` always finish within a deadline.

use std::process::{Command, Stdio};
use std::time::Duration;

/// Default timeout for short detect / `--version` probes.
pub const DETECT_TIMEOUT: Duration = Duration::from_secs(8);
/// Default timeout for `pi --list-models` (and similar discovery).
pub const LIST_MODELS_TIMEOUT: Duration = Duration::from_secs(20);

/// Run a command with a hard wall-clock timeout. Kills the process group on expiry.
pub fn run_command_with_timeout(
    mut cmd: Command,
    timeout: Duration,
) -> Result<(i32, String, String), String> {
    crate::core::pi::guard_no_real_pi(&cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
    }

    let child = cmd
        .spawn()
        .map_err(|e| format!("spawn failed: {e}"))?;
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });

    match rx.recv_timeout(timeout) {
        Ok(Ok(output)) => {
            let code = output
                .status
                .code()
                .unwrap_or(if output.status.success() { 0 } else { -1 });
            let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            Ok((code, stdout, stderr))
        }
        Ok(Err(e)) => Err(format!("wait failed: {e}")),
        Err(_) => {
            #[cfg(unix)]
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
            #[cfg(not(unix))]
            {
                let _ = Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .status();
            }
            let _ = rx.recv_timeout(Duration::from_secs(2));
            Err(format!("command timed out after {}s", timeout.as_secs()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn timeout_kills_long_sleep() {
        let mut cmd = Command::new("sleep");
        cmd.arg("30");
        let err = run_command_with_timeout(cmd, Duration::from_millis(200)).unwrap_err();
        assert!(
            err.contains("timed out"),
            "expected timeout error, got {err}"
        );
    }

    #[test]
    fn success_returns_stdout() {
        let mut cmd = Command::new("printf");
        cmd.arg("hello");
        let (code, stdout, _) =
            run_command_with_timeout(cmd, Duration::from_secs(2)).expect("printf");
        assert_eq!(code, 0);
        assert_eq!(stdout, "hello");
    }
}
