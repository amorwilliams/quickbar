//! Adapter for `type: script` tools (bash / node / deno entrypoints).

use crate::core::actions::{ActionError, ActionResult};
use crate::core::plugin::{ActionParams, ToolPlugin};
use crate::core::registry::{Tool, ToolType};
use crate::core::script;
use crate::core::status::ToolRuntimeStatus;

pub struct ScriptPlugin;

impl ToolPlugin for ScriptPlugin {
    fn id(&self) -> &'static str {
        "script"
    }

    fn matches(&self, tool: &Tool) -> bool {
        script::is_script_tool(tool)
            || tool.tool_type == ToolType::Script
            || tool.runtime.is_some()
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
        script::run_action(tool, action)
    }

    fn provides_status(&self, tool: &Tool) -> bool {
        tool.status
            .as_ref()
            .map(|s| s.kind == "script")
            .unwrap_or(false)
    }

    fn probe_status(&self, tool: &Tool) -> Option<ToolRuntimeStatus> {
        let spec = tool.status.as_ref()?;
        if spec.kind != "script" {
            return None;
        }
        Some(script::probe_status(tool, spec))
    }
}
