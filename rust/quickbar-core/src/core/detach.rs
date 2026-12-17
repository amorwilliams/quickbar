//! Detach spawned children from the caller's session/process group (Unix).
//! Prevents Splash / helper processes from dying when the tray daemon exits.

use std::process::Command;

/// Make the child a new session leader (`setsid`) so it survives parent death.
#[cfg(unix)]
pub fn detach_session(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    unsafe {
        cmd.pre_exec(|| {
            // Ignore failure if already a session leader.
            let _ = libc::setsid();
            Ok(())
        });
    }
}

#[cfg(not(unix))]
pub fn detach_session(_cmd: &mut Command) {}
