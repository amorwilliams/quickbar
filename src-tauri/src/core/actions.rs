use crate::core::registry::{Tool, ToolAction, ToolType};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashSet;
use std::env;
use std::process::{Command, Stdio};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ActionError {
    #[error("tool not found: {0}")]
    ToolNotFound(String),
    #[error("action not found: {0}/{1}")]
    ActionNotFound(String, String),
    #[error("tool {0} is busy (action already running)")]
    Busy(String),
    #[error("unsupported tool type for action: {0}")]
    UnsupportedType(String),
    #[error("action missing required field: {0}")]
    MissingField(String),
    #[error("failed to run command: {0}")]
    Exec(String),
    #[error("command exited with status {0}: {1}")]
    ExitStatus(i32, String),
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionResult {
    pub tool_id: String,
    pub action_id: String,
    pub ok: bool,
    pub message: String,
}

#[derive(Clone, Default)]
pub struct ActionRunner {
    inflight: Arc<Mutex<HashSet<String>>>,
}

impl ActionRunner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_busy(&self, tool_id: &str) -> bool {
        self.inflight.lock().contains(tool_id)
    }

    pub fn run(
        &self,
        tool: &Tool,
        action_id: &str,
        model: Option<&str>,
    ) -> Result<ActionResult, ActionError> {
        {
            let mut guard = self.inflight.lock();
            if guard.contains(&tool.id) {
                return Err(ActionError::Busy(tool.id.clone()));
            }
            guard.insert(tool.id.clone());
        }

        let result = run_action_inner(tool, action_id, model);
        self.inflight.lock().remove(&tool.id);
        result
    }
}

pub fn run_action(tool: &Tool, action_id: &str) -> Result<ActionResult, ActionError> {
    ActionRunner::new().run(tool, action_id, None)
}

pub fn run_action_with_model(
    tool: &Tool,
    action_id: &str,
    model: Option<&str>,
) -> Result<ActionResult, ActionError> {
    ActionRunner::new().run(tool, action_id, model)
}

fn run_action_inner(
    tool: &Tool,
    action_id: &str,
    model: Option<&str>,
) -> Result<ActionResult, ActionError> {
    if crate::core::splash::is_splash_tool(tool) {
        // Splash actions are dynamic (start [model] / stop); YAML may only declare stop.
        return crate::core::splash::run_action(tool, action_id, model)
            .map(|message| ActionResult {
                tool_id: tool.id.clone(),
                action_id: action_id.to_string(),
                ok: true,
                message,
            })
            .map_err(|e| ActionError::Exec(e.to_string()));
    }

    let action = tool
        .actions
        .iter()
        .find(|a| a.id == action_id)
        .ok_or_else(|| ActionError::ActionNotFound(tool.id.clone(), action_id.to_string()))?;

    match tool.tool_type {
        ToolType::Command => run_command_action(tool, action),
        ToolType::App => run_app_action(tool, action),
        ToolType::Url => run_url_action(tool, action),
        ToolType::Builtin | ToolType::Unknown => Err(ActionError::UnsupportedType(format!(
            "{:?}",
            tool.tool_type
        ))),
    }
}

fn run_command_action(tool: &Tool, action: &ToolAction) -> Result<ActionResult, ActionError> {
    let cmd = action
        .command
        .as_deref()
        .ok_or_else(|| ActionError::MissingField("command".into()))?
        .trim();
    if cmd.is_empty() {
        return Err(ActionError::MissingField("command".into()));
    }

    let mut command = Command::new("/bin/zsh");
    command
        .arg("-lc")
        .arg(cmd)
        .env("PATH", enriched_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(root) = project_root() {
        command.env("QUICKBAR_ROOT", &root);
        command.current_dir(&root);
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }

    let output = command
        .output()
        .map_err(|e| ActionError::Exec(e.to_string()))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let combined = if stderr.is_empty() {
        stdout.clone()
    } else if stdout.is_empty() {
        stderr.clone()
    } else {
        format!("{stdout}\n{stderr}")
    };

    if output.status.success() {
        Ok(ActionResult {
            tool_id: tool.id.clone(),
            action_id: action.id.clone(),
            ok: true,
            message: if combined.is_empty() {
                "ok".into()
            } else {
                combined
            },
        })
    } else {
        let code = output.status.code().unwrap_or(-1);
        Err(ActionError::ExitStatus(
            code,
            if combined.is_empty() {
                format!("exit {code}")
            } else {
                combined
            },
        ))
    }
}

fn run_app_action(tool: &Tool, action: &ToolAction) -> Result<ActionResult, ActionError> {
    let target = action
        .app
        .as_deref()
        .or(action.path.as_deref())
        .or(action.command.as_deref())
        .ok_or_else(|| ActionError::MissingField("app/path".into()))?;

    let status = if cfg!(target_os = "macos") && !target.contains('/') && !target.ends_with(".app")
    {
        Command::new("open")
            .args(["-a", target])
            .status()
            .map_err(|e| ActionError::Exec(e.to_string()))?
    } else if cfg!(target_os = "macos") && target.ends_with(".app") {
        Command::new("open")
            .arg(target)
            .status()
            .map_err(|e| ActionError::Exec(e.to_string()))?
    } else {
        open::that(target).map_err(|e| ActionError::Exec(e.to_string()))?;
        return Ok(ActionResult {
            tool_id: tool.id.clone(),
            action_id: action.id.clone(),
            ok: true,
            message: format!("opened {target}"),
        });
    };

    if status.success() {
        Ok(ActionResult {
            tool_id: tool.id.clone(),
            action_id: action.id.clone(),
            ok: true,
            message: format!("opened {target}"),
        })
    } else {
        Err(ActionError::ExitStatus(
            status.code().unwrap_or(-1),
            format!("failed to open {target}"),
        ))
    }
}

fn run_url_action(tool: &Tool, action: &ToolAction) -> Result<ActionResult, ActionError> {
    let url = action
        .url
        .as_deref()
        .or(action.command.as_deref())
        .ok_or_else(|| ActionError::MissingField("url".into()))?;
    open::that(url).map_err(|e| ActionError::Exec(e.to_string()))?;
    Ok(ActionResult {
        tool_id: tool.id.clone(),
        action_id: action.id.clone(),
        ok: true,
        message: format!("opened {url}"),
    })
}

fn enriched_path() -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(home) = env::var_os("HOME") {
        parts.push(format!("{}/.local/bin", home.to_string_lossy()));
        parts.push(format!("{}/.cargo/bin", home.to_string_lossy()));
    }
    parts.push("/opt/homebrew/bin".into());
    parts.push("/usr/local/bin".into());
    if let Ok(path) = env::var("PATH") {
        parts.push(path);
    }
    parts.join(":")
}

fn project_root() -> Option<std::path::PathBuf> {
    if let Ok(root) = env::var("QUICKBAR_ROOT") {
        let p = std::path::PathBuf::from(root);
        if p.is_dir() {
            return Some(p);
        }
    }
    let tools = crate::core::paths::resolve_tools_dir();
    tools.parent().map(|p| p.to_path_buf())
}
