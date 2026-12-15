//! Adapter for YAML-declared `command` / `app` / `url` tools.

use crate::core::actions::{ActionError, ActionResult};
use crate::core::plugin::{ActionParams, ToolPlugin};
use crate::core::registry::{Tool, ToolAction, ToolType};
use crate::core::status::ToolRuntimeStatus;
use std::env;
use std::process::{Command, Stdio};

pub struct DeclarativePlugin;

impl ToolPlugin for DeclarativePlugin {
    fn id(&self) -> &'static str {
        "declarative"
    }

    fn matches(&self, tool: &Tool) -> bool {
        matches!(
            tool.tool_type,
            ToolType::Command | ToolType::App | ToolType::Url
        )
    }

    fn run_action(
        &self,
        tool: &Tool,
        action_id: &str,
        _params: &ActionParams<'_>,
    ) -> Result<ActionResult, ActionError> {
        let action = tool
            .actions
            .iter()
            .find(|a| a.id == action_id)
            .ok_or_else(|| ActionError::ActionNotFound(tool.id.clone(), action_id.to_string()))?;

        match tool.tool_type {
            ToolType::Command => run_command_action(tool, action),
            ToolType::App => run_app_action(tool, action),
            ToolType::Url => run_url_action(tool, action),
            _ => Err(ActionError::UnsupportedType(format!("{:?}", tool.tool_type))),
        }
    }

    fn provides_status(&self, tool: &Tool) -> bool {
        tool.status.is_some()
    }

    fn probe_status(&self, tool: &Tool) -> Option<ToolRuntimeStatus> {
        // Port/http/script YAML probing stays in core::status fallback.
        let _ = tool;
        None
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

    let mut command = crate::core::platform::shell_command(cmd);
    command
        .env("PATH", crate::core::platform::enriched_path())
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
