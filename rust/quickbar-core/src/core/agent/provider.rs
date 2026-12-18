//! AgentProvider trait — App AI goes through agents, not raw HTTP endpoints.

use super::types::{AgentModel, AgentProviderMeta};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Extensible AI agent backend (Pi today; Claude / Codex / GPT later).
///
/// Call sites resolve an agent + model once, then invoke
/// [`AgentProvider::complete`] (or higher-level helpers). New agents need only
/// an adapter + registry entry — no changes to chat / draft / automation wiring.
pub trait AgentProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn meta(&self) -> AgentProviderMeta;

    /// Discover models dynamically (e.g. `pi --list-models`). Never hardcode catalogs.
    fn list_models(&self) -> Result<Vec<AgentModel>, String>;

    /// Non-streaming text completion. Supports cancel via `cancel` when the
    /// implementation spawns a child process.
    fn complete(
        &self,
        nested_provider: &str,
        model: &str,
        system: &str,
        user: &str,
        cancel: Option<&Arc<AtomicBool>>,
    ) -> Result<String, String>;
}
