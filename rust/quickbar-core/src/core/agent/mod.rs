//! Agent Provider architecture — App AI goes through configured agents.
//!
//! Splash / Ollama remain tool plugins for local model *service* management
//! (start/stop/status/catalog). Their OpenAI HTTP endpoints are **not** App AI
//! providers; when Pi lists splash/ollama models, they are used via Pi.
//!
//! Extension: add an [`AgentProvider`] adapter and [`registry::AgentRegistry::register`]
//! it. Chat, intent, automation, suggestions, and creator already call
//! [`resolve::resolve_agent_model`] + registry complete.

mod feature;
mod pi;
mod provider;
mod registry;
mod resolve;
mod types;

pub use feature::{
    is_follow_override, module_agent_prefs_json, normalize_module_override, resolve_feature_agent,
    resolve_feature_agent_with, AiFeature,
};
pub use pi::{pi_enabled_in_prefs, PiAgentProvider};
pub use provider::AgentProvider;
pub use registry::{agents_status_json, default_registry, future_agent_placeholders, AgentRegistry};
pub use resolve::{
    match_label_in_catalog, no_agent_model_error, normalize_storage_label,
    resolve_agent_model, resolve_agent_model_soft, resolve_agent_model_soft_with,
    resolve_agent_model_with, unavailable_override_error,
};
pub use types::{
    is_placeholder_model, parse_pi_model_ref, pi_storage_label, title_case_provider, AgentModel,
    AgentProviderMeta, ModelLocality, ModelSource, ResolvedAgentModel,
};
