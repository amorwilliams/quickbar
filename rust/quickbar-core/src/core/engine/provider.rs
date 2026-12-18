//! EngineProvider trait — local model service management.

use super::config::EngineConfig;
use super::descriptor::EngineDescriptor;
use super::types::{EngineActionResult, EngineModel, EngineStatus};
use std::path::PathBuf;

/// Extensible local model engine (Splash / Ollama today; llama.cpp / MLX later).
///
/// App AI does **not** call engines over HTTP directly — agents (Pi) may use
/// them via their own provider config. Engines manage start/stop, directories,
/// model load/switch, and logs.
pub trait EngineProvider: Send + Sync {
    fn id(&self) -> &'static str;

    fn descriptor(&self) -> EngineDescriptor {
        super::descriptor::EngineCatalog::get(self.id()).unwrap_or_else(|| EngineDescriptor {
            id: self.id().into(),
            name: self.id().into(),
            icon: "cpu".into(),
            executable: self.id().into(),
            default_port: 0,
            docs_url: None,
            capabilities: super::descriptor::EngineCapabilities::placeholder(),
            config_fields: super::descriptor::EngineConfigField::placeholder_fields(),
            placeholder: true,
            install_hint: None,
        })
    }

    /// Probe running state / version / current model (must be bounded / non-blocking long I/O).
    fn probe(&self, cfg: &EngineConfig) -> EngineStatus;

    /// Discover models (chat + embedding when supported).
    fn list_models(&self, cfg: &EngineConfig) -> Result<Vec<EngineModel>, String>;

    fn start(&self, cfg: &EngineConfig) -> Result<EngineActionResult, String>;

    fn stop(&self, cfg: &EngineConfig) -> Result<EngineActionResult, String>;

    fn restart(&self, cfg: &EngineConfig) -> Result<EngineActionResult, String> {
        let _ = self.stop(cfg);
        self.start(cfg)
    }

    fn switch_model(&self, cfg: &EngineConfig, model: &str) -> Result<EngineActionResult, String>;

    fn pull_model(&self, cfg: &EngineConfig, model: &str) -> Result<EngineActionResult, String> {
        let _ = (cfg, model);
        Err(format!("引擎 `{}` 不支持下载模型", self.id()))
    }

    fn logs_path(&self, cfg: &EngineConfig) -> Option<PathBuf>;
}
