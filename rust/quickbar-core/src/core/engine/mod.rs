//! Model Engine Provider architecture — local model service management.
//!
//! Splash / Ollama are engines (start/stop/status/catalog/directories).
//! App AI goes through [`crate::core::agent::AgentProvider`], not engines.
//!
//! Extension: add an [`EngineProvider`] adapter and
//! [`registry::EngineRegistry::register`] it. Settings「模型引擎」is
//! descriptor-driven via [`EngineCatalog`].

mod cache;
mod config;
mod descriptor;
mod ollama;
mod provider;
mod registry;
mod splash;
mod types;

pub use config::{
    apply_engine_config, engine_config_from_prefs, migrate_engines_prefs, EngineConfig,
    EngineConfigPatch, EnginesConfig,
};
pub use descriptor::{
    EngineCapabilities, EngineCatalog, EngineConfigField, EngineConfigFieldKind, EngineDescriptor,
};
pub use ollama::OllamaEngine;
pub use provider::EngineProvider;
pub use registry::{
    default_registry, engines_status_json, future_engine_placeholders, refresh_engines_status_json,
    schedule_startup_scan, EngineRegistry,
};
pub use splash::SplashEngine;
pub use types::{
    EngineActionResult, EngineDetectStatus, EngineModel, EngineModelKind, EngineRunState,
    EngineStatus,
};

/// Cache-only engine statuses (never probes, never kicks a refresh).
pub(crate) fn cached_status() -> (Vec<EngineStatus>, Option<String>, bool, Option<u64>) {
    cache::cached_status()
}
