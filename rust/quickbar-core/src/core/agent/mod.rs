//! Agent Provider architecture — App AI goes through configured agents.
//!
//! Splash / Ollama remain tool plugins for local model *service* management
//! (start/stop/status/catalog). Their OpenAI HTTP endpoints are **not** App AI
//! providers; when Pi lists splash/ollama models, they are used via Pi.
//!
//! Extension: add an [`AgentProvider`] adapter and [`registry::AgentRegistry::register`]
//! it. Chat, intent, automation, suggestions, and creator already call
//! [`resolve::resolve_agent_model`] + registry complete.

mod cache;
mod cli_adapter;
mod config;
mod descriptor;
mod feature;
mod permissions;
mod pi;
mod process;
mod provider;
mod registry;
mod resolve;
mod types;

pub use cli_adapter::{CliAgentAdapter, PlaceholderCliProvider};
pub use config::{
    apply_provider_config, effort_options_for_model, migrate_agents_prefs,
    provider_config_from_prefs, AgentsConfig, AgentsDefault, ModuleAgentOverride, ProviderConfig,
    ProviderConfigPatch,
};
pub use descriptor::{
    AgentCapabilities, AgentCatalog, AgentConfigField, AgentConfigFieldKind, AgentDescriptor,
    DetectStatus,
};
pub use feature::{
    is_follow_override, module_agent_prefs_json, module_effort, normalize_module_override,
    pi_target_for_agent, resolve_feature_agent_cached,
    resolve_feature_agent, resolve_feature_agent_with, AiFeature,
};
pub use permissions::{
    apply_agent_permissions, decide_capability_permission, effective_permission_mode,
    global_permission_mode, migrate_permission_prefs, provider_permission_override,
    resolve_effective_for_provider, AgentPermissionMode, AgentPermissionsView, PermissionDecision,
};
pub use pi::{pi_enabled_in_prefs, PiAgentProvider};
pub use provider::{AgentProvider, ProviderProbe, ProviderTestResult};
pub use process::{run_command_with_timeout, DETECT_TIMEOUT, LIST_MODELS_TIMEOUT};
pub use registry::{
    agents_status_json, default_registry, future_agent_placeholders, refresh_agents_status_json,
    AgentRegistry,
};
pub use resolve::{
    match_label_in_catalog, no_agent_model_error, normalize_storage_label, resolve_agent_model,
    resolve_agent_model_soft, resolve_agent_model_soft_with, resolve_agent_model_with,
    unavailable_override_error,
};
pub use types::{
    is_placeholder_model, parse_pi_model_ref, pi_storage_label, title_case_provider, AgentModel,
    AgentProviderMeta, ModelLocality, ModelSource, ResolvedAgentModel,
};
