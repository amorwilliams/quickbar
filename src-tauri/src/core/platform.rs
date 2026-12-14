//! OS-specific helpers kept in one place so Windows/Linux ports stay tractable.
use std::env;
use std::process::Command;

/// Shell used for `type: command` tool actions.
/// macOS/Linux: `/bin/zsh` if present else `/bin/sh`; Windows: `cmd.exe /C`.
pub fn shell_command(script: &str) -> Command {
    #[cfg(target_os = "windows")]
    {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(script);
        return c;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let shell = if std::path::Path::new("/bin/zsh").exists() {
            "/bin/zsh"
        } else {
            "/bin/sh"
        };
        let mut c = Command::new(shell);
        c.arg("-lc").arg(script);
        c
    }
}

/// PATH for spawned tool commands (Unix colon / Windows semicolon).
pub fn enriched_path() -> String {
    #[cfg(target_os = "windows")]
    {
        let mut parts: Vec<String> = Vec::new();
        if let Ok(path) = env::var("PATH") {
            parts.push(path);
        }
        if let Ok(local) = env::var("LOCALAPPDATA") {
            parts.insert(0, format!("{local}\\Programs"));
        }
        return parts.join(";");
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut parts: Vec<String> = Vec::new();
        if let Some(home) = env::var_os("HOME") {
            parts.push(format!("{}/.local/bin", home.to_string_lossy()));
            parts.push(format!("{}/.cargo/bin", home.to_string_lossy()));
        }
        // Homebrew on Apple Silicon / Intel — harmless no-ops if missing.
        parts.push("/opt/homebrew/bin".into());
        parts.push("/usr/local/bin".into());
        if let Ok(path) = env::var("PATH") {
            parts.push(path);
        }
        parts.join(":")
    }
}
