use crate::core::plugin::{runtime, ActionParams};
use crate::core::registry::Tool;
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashSet;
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

        let result = runtime().run_action(
            tool,
            action_id,
            &ActionParams { model },
        );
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
