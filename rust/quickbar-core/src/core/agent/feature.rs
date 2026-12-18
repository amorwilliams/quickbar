//! Per-feature (module) AgentProvider + model resolution.
//!
//! Granularity: global default agent/model, with optional overrides for
//! suggest / chat / automation / creator. No per-session provider picker —
//! session / automation `agent.model` only overrides the **model** within the
//! resolved provider (or a full `pi:…` label for compatibility).

use super::registry::{default_registry, AgentRegistry};
use super::resolve::{match_label_in_catalog, resolve_agent_model_soft_with};
use super::types::{
    is_placeholder_model, parse_pi_model_ref, AgentModel, ModelSource, ResolvedAgentModel,
};
use crate::core::prefs::Prefs;

/// App AI feature modules that may override the global default agent/model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiFeature {
    Suggest,
    Chat,
    Automation,
    Creator,
}

impl AiFeature {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Suggest => "suggest",
            Self::Chat => "chat",
            Self::Automation => "automation",
            Self::Creator => "creator",
        }
    }

    /// Prefs field holding this module's override (`follow` / `pi` / `pi:…`).
    pub fn prefs_override<'a>(self, prefs: &'a Prefs) -> Option<&'a str> {
        match self {
            Self::Suggest => prefs.agent_suggest.as_deref(),
            Self::Chat => prefs.agent_chat.as_deref(),
            Self::Automation => prefs.agent_automation.as_deref(),
            Self::Creator => prefs.agent_creator.as_deref(),
        }
    }
}

/// True when a module override means “use global default”.
pub fn is_follow_override(raw: Option<&str>) -> bool {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => true,
        Some(s) => {
            let l = s.to_ascii_lowercase();
            l == "follow" || l == "default" || l == "auto" || l == "global"
        }
    }
}

/// Normalize a module override for storage. Empty / follow → None.
pub fn normalize_module_override(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || is_follow_override(Some(t)) {
        return None;
    }
    if let Some((p, m)) = parse_pi_model_ref(t) {
        return Some(format!("pi:{p}/{m}"));
    }
    let lower = t.to_ascii_lowercase();
    // Bare agent id (future-proof; currently only `pi`).
    if lower == "pi" || lower == "claude" || lower == "codex" || lower == "gpt" {
        return Some(lower);
    }
    // Legacy / full model labels — keep for resolve-time mapping.
    Some(t.to_string())
}

/// Resolve agent+model for a feature.
///
/// Priority (high → low):
/// 1. `object_override` — session model / automation `agent.model` (must resolve)
/// 2. Module prefs override (`agent_suggest` / `agent_chat` / …) when not follow
/// 3. Global `default_llm_model` (+ preferred `default_agent`)
/// 4. First available model from enabled providers
///
/// Soft: unavailable object/module overrides fall through (except callers that
/// need hard fail should check Override source themselves).
pub fn resolve_feature_agent(
    feature: AiFeature,
    object_override: Option<&str>,
    prefs: &Prefs,
) -> Option<ResolvedAgentModel> {
    resolve_feature_agent_with(&default_registry(), feature, object_override, prefs)
}

pub fn resolve_feature_agent_with(
    registry: &AgentRegistry,
    feature: AiFeature,
    object_override: Option<&str>,
    prefs: &Prefs,
) -> Option<ResolvedAgentModel> {
    let catalog = registry.list_all_models();
    let preferred_agent = prefs
        .default_agent
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("pi");

    // 1) Object-level model override (session / automation).
    if let Some(raw) = object_override {
        let t = raw.trim();
        if !t.is_empty() && !is_placeholder_model(t) {
            if let Some(resolved) = match_label_in_catalog(&catalog, t) {
                return Some(ResolvedAgentModel {
                    source: ModelSource::Override,
                    ..resolved
                });
            }
            // Soft fallthrough — module/global may still work.
        }
    }

    // 2) Module override.
    let module_raw = feature.prefs_override(prefs);
    if !is_follow_override(module_raw) {
        if let Some(raw) = module_raw {
            if let Some(resolved) = resolve_module_value(&catalog, raw, preferred_agent) {
                return Some(ResolvedAgentModel {
                    source: ModelSource::Module,
                    ..resolved
                });
            }
            // Unavailable module override → ignore (fall through to global).
        }
    }

    // 3–4) Global default model, preferring default_agent when discovering.
    if let Some(mut resolved) =
        resolve_agent_model_soft_with(registry, None, prefs.default_llm_model.as_deref())
    {
        if resolved.source == ModelSource::Discovered {
            if let Some(m) = first_for_agent(&catalog, preferred_agent) {
                resolved = ResolvedAgentModel {
                    agent_id: m.agent_id.clone(),
                    nested_provider: m.nested_provider.clone(),
                    model: m.model.clone(),
                    label: m.id.clone(),
                    source: ModelSource::Discovered,
                    locality: m.locality,
                };
            }
        }
        // Prefs / discovered both OK.
        if resolved.source == ModelSource::Prefs {
            // Keep Prefs; optionally verify agent matches preferred when label is pi.
        }
        return Some(resolved);
    }

    first_for_agent(&catalog, preferred_agent).map(|m| ResolvedAgentModel {
        agent_id: m.agent_id.clone(),
        nested_provider: m.nested_provider.clone(),
        model: m.model.clone(),
        label: m.id.clone(),
        source: ModelSource::Discovered,
        locality: m.locality,
    })
}

fn resolve_module_value(
    catalog: &[AgentModel],
    raw: &str,
    preferred_agent: &str,
) -> Option<ResolvedAgentModel> {
    let t = raw.trim();
    if t.is_empty() || is_placeholder_model(t) {
        return None;
    }
    // Full model label.
    if let Some(r) = match_label_in_catalog(catalog, t) {
        return Some(r);
    }
    // Bare agent id → first available model for that agent.
    let agent_id = t.to_ascii_lowercase();
    if agent_id == "pi" || agent_id == "claude" || agent_id == "codex" || agent_id == "gpt" {
        return first_for_agent(catalog, &agent_id).map(|m| ResolvedAgentModel {
            agent_id: m.agent_id.clone(),
            nested_provider: m.nested_provider.clone(),
            model: m.model.clone(),
            label: m.id.clone(),
            source: ModelSource::Module,
            locality: m.locality,
        });
    }
    let _ = preferred_agent;
    None
}

fn first_for_agent<'a>(catalog: &'a [AgentModel], agent_id: &str) -> Option<&'a AgentModel> {
    catalog
        .iter()
        .find(|m| m.available && m.agent_id.eq_ignore_ascii_case(agent_id))
        .or_else(|| catalog.iter().find(|m| m.available))
}

/// Providers that support a module, for Settings pickers.
pub fn providers_for_module(module: &str) -> Vec<String> {
    use super::descriptor::AgentCatalog;
    AgentCatalog::all()
        .into_iter()
        .filter(|d| !d.placeholder && d.capabilities.supports_module(module))
        .map(|d| d.id)
        .collect()
}

/// Snapshot for Settings / IPC.
pub fn module_agent_prefs_json(prefs: &Prefs) -> serde_json::Value {
    serde_json::json!({
        "defaultAgent": prefs.default_agent.clone().unwrap_or_else(|| "pi".into()),
        "defaultModel": prefs.default_llm_model.clone().unwrap_or_default(),
        "defaultEffort": prefs.default_effort.clone().unwrap_or_else(|| "default".into()),
        "suggest": prefs.agent_suggest.clone().unwrap_or_else(|| "follow".into()),
        "chat": prefs.agent_chat.clone().unwrap_or_else(|| "follow".into()),
        "automation": prefs.agent_automation.clone().unwrap_or_else(|| "follow".into()),
        "creator": prefs.agent_creator.clone().unwrap_or_else(|| "follow".into()),
        "providersByModule": {
            "suggest": providers_for_module("suggest"),
            "chat": providers_for_module("chat"),
            "automation": providers_for_module("automation"),
            "creator": providers_for_module("creator"),
        },
        "resolved": {
            "suggest": resolve_feature_agent(AiFeature::Suggest, None, prefs).map(|r| r.label),
            "chat": resolve_feature_agent(AiFeature::Chat, None, prefs).map(|r| r.label),
            "automation": resolve_feature_agent(AiFeature::Automation, None, prefs).map(|r| r.label),
            "creator": resolve_feature_agent(AiFeature::Creator, None, prefs).map(|r| r.label),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::agent::pi::PiAgentProvider;
    use crate::core::agent::registry::AgentRegistry;
    use std::sync::Arc;

    /// Caller must hold `TEST_ENV_LOCK`.
    fn fixture_registry(table: &str) -> (AgentRegistry, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "qb-feat-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.txt");
        std::fs::write(&path, table).unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let mut reg = AgentRegistry::new();
        reg.register(Arc::new(PiAgentProvider::new()));
        (reg, dir)
    }

    #[test]
    fn module_override_beats_global() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (reg, dir) = fixture_registry(
            "provider  model\nbailian  qwen3.8-max  128K  16K  yes  no\ndeepseek  deepseek-flash  1M  1K  yes  yes\n",
        );
        let mut prefs = Prefs::default();
        prefs.default_llm_model = Some("pi:bailian/qwen3.8-max".into());
        prefs.agent_chat = Some("pi:deepseek/deepseek-flash".into());
        let chat = resolve_feature_agent_with(&reg, AiFeature::Chat, None, &prefs).unwrap();
        assert_eq!(chat.source, ModelSource::Module);
        assert_eq!(chat.label, "pi:deepseek/deepseek-flash");
        let suggest = resolve_feature_agent_with(&reg, AiFeature::Suggest, None, &prefs).unwrap();
        assert_eq!(suggest.source, ModelSource::Prefs);
        assert_eq!(suggest.label, "pi:bailian/qwen3.8-max");
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn object_override_beats_module() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (reg, dir) = fixture_registry(
            "provider  model\nbailian  qwen3.8-max  128K  16K  yes  no\ndeepseek  deepseek-flash  1M  1K  yes  yes\n",
        );
        let mut prefs = Prefs::default();
        prefs.agent_automation = Some("pi:bailian/qwen3.8-max".into());
        let r = resolve_feature_agent_with(
            &reg,
            AiFeature::Automation,
            Some("pi:deepseek/deepseek-flash"),
            &prefs,
        )
        .unwrap();
        assert_eq!(r.source, ModelSource::Override);
        assert_eq!(r.label, "pi:deepseek/deepseek-flash");
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unavailable_module_falls_to_global() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (reg, dir) = fixture_registry(
            "provider  model\nbailian  qwen3.8-max  128K  16K  yes  no\n",
        );
        let mut prefs = Prefs::default();
        prefs.default_llm_model = Some("pi:bailian/qwen3.8-max".into());
        prefs.agent_suggest = Some("pi:missing/nope".into());
        let r = resolve_feature_agent_with(&reg, AiFeature::Suggest, None, &prefs).unwrap();
        assert_eq!(r.label, "pi:bailian/qwen3.8-max");
        assert_eq!(r.source, ModelSource::Prefs);
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn follow_normalize() {
        assert!(normalize_module_override("follow").is_none());
        assert!(normalize_module_override("").is_none());
        assert_eq!(
            normalize_module_override("pi:bailian/qwen").as_deref(),
            Some("pi:bailian/qwen")
        );
        assert_eq!(normalize_module_override("Pi").as_deref(), Some("pi"));
    }
}
