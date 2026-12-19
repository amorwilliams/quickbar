//! Unified agent+model resolution for all App AI features.
//!
//! Priority: explicit override → prefs default → first available catalog model.
//! Legacy Splash/Ollama HTTP labels map onto Pi nested models when listed.

use super::registry::{default_registry, AgentRegistry};
use super::types::{
    is_placeholder_model, parse_pi_model_ref, pi_storage_label, AgentModel, ModelSource,
    ResolvedAgentModel,
};

/// Resolve `(agent_provider, model)` for chat / draft / automation / suggestions.
///
/// `explicit_override` — session model or automation `agent.model`.
/// `prefs_default` — prefs `default_llm_model` (may be legacy `local/…` / `ollama/…`).
pub fn resolve_agent_model(
    explicit_override: Option<&str>,
    prefs_default: Option<&str>,
) -> Option<ResolvedAgentModel> {
    resolve_agent_model_with(&default_registry(), explicit_override, prefs_default)
}

pub fn resolve_agent_model_with(
    registry: &AgentRegistry,
    explicit_override: Option<&str>,
    prefs_default: Option<&str>,
) -> Option<ResolvedAgentModel> {
    let catalog = registry.list_all_models();

    if let Some(raw) = explicit_override {
        let t = raw.trim();
        if !t.is_empty() && !is_placeholder_model(t) {
            if let Some(resolved) = match_label_in_catalog(&catalog, t) {
                return Some(ResolvedAgentModel {
                    source: ModelSource::Override,
                    ..resolved
                });
            }
            // Hard-fail path for callers that need Override; return None so they
            // can distinguish unavailable override from soft discovery.
            return None;
        }
    }

    if let Some(raw) = prefs_default {
        let t = raw.trim();
        if !t.is_empty() && !is_placeholder_model(t) {
            if let Some(resolved) = match_label_in_catalog(&catalog, t) {
                return Some(ResolvedAgentModel {
                    source: ModelSource::Prefs,
                    ..resolved
                });
            }
        }
    }

    first_available(&catalog).map(|m| ResolvedAgentModel {
        agent_id: m.agent_id.clone(),
        nested_provider: m.nested_provider.clone(),
        model: m.model.clone(),
        label: m.id.clone(),
        source: ModelSource::Discovered,
        locality: m.locality,
    })
}

/// Like [`resolve_agent_model`], but an unavailable explicit override falls through
/// to prefs / discovery (used by soft AI draft / intent).
pub fn resolve_agent_model_soft(
    explicit_override: Option<&str>,
    prefs_default: Option<&str>,
) -> Option<ResolvedAgentModel> {
    resolve_agent_model_soft_with(&default_registry(), explicit_override, prefs_default)
}

pub fn resolve_agent_model_soft_with(
    registry: &AgentRegistry,
    explicit_override: Option<&str>,
    prefs_default: Option<&str>,
) -> Option<ResolvedAgentModel> {
    let catalog = registry.list_all_models();
    resolve_agent_model_soft_catalog(&catalog, explicit_override, prefs_default)
}

/// Soft resolution against a caller-supplied catalog (cached snapshot callers).
pub fn resolve_agent_model_soft_catalog(
    catalog: &[AgentModel],
    explicit_override: Option<&str>,
    prefs_default: Option<&str>,
) -> Option<ResolvedAgentModel> {

    if let Some(raw) = explicit_override {
        let t = raw.trim();
        if !t.is_empty() && !is_placeholder_model(t) {
            if let Some(resolved) = match_label_in_catalog(catalog, t) {
                return Some(ResolvedAgentModel {
                    source: ModelSource::Override,
                    ..resolved
                });
            }
        }
    }

    if let Some(raw) = prefs_default {
        let t = raw.trim();
        if !t.is_empty() && !is_placeholder_model(t) {
            if let Some(resolved) = match_label_in_catalog(catalog, t) {
                return Some(ResolvedAgentModel {
                    source: ModelSource::Prefs,
                    ..resolved
                });
            }
        }
    }

    first_available(catalog).map(|m| ResolvedAgentModel {
        agent_id: m.agent_id.clone(),
        nested_provider: m.nested_provider.clone(),
        model: m.model.clone(),
        label: m.id.clone(),
        source: ModelSource::Discovered,
        locality: m.locality,
    })
}

fn first_available(catalog: &[AgentModel]) -> Option<&AgentModel> {
    catalog.iter().find(|m| m.available)
}

/// Map a user/storage label onto a catalog entry (Pi-first, with legacy aliases).
pub fn match_label_in_catalog(catalog: &[AgentModel], label: &str) -> Option<ResolvedAgentModel> {
    let raw = label.trim();
    if raw.is_empty() || is_placeholder_model(raw) {
        return None;
    }

    // Exact storage id.
    if let Some(m) = catalog.iter().find(|m| m.id == raw && m.available) {
        return Some(from_catalog(m));
    }

    // Explicit pi: / pi/ forms (also accept unavailable? no — require available).
    if let Some((provider, model)) = parse_pi_model_ref(raw) {
        return find_pi(catalog, &provider, &model);
    }

    // Legacy HTTP-era labels → Pi nested models.
    if let Some(resolved) = map_legacy_http_label(catalog, raw) {
        return Some(resolved);
    }

    // Bare `provider/model` that matches the Pi catalog.
    if let Some((provider, model)) = raw.split_once('/') {
        let provider = provider.trim();
        let model = model.trim();
        if !provider.is_empty()
            && !model.is_empty()
            && !provider.contains(':')
            && !provider.eq_ignore_ascii_case("local")
        {
            if let Some(r) = find_pi(catalog, provider, model) {
                return Some(r);
            }
        }
    }

    None
}

/// Map legacy Splash/Ollama-centric labels onto Pi catalog entries when present.
pub fn map_legacy_http_label(catalog: &[AgentModel], raw: &str) -> Option<ResolvedAgentModel> {
    let lower = raw.to_ascii_lowercase();

    if lower.starts_with("ollama/") || lower.starts_with("ollama:") {
        let id = raw
            .split_once(['/', ':'])
            .map(|(_, r)| r)
            .unwrap_or(raw)
            .trim();
        // Prefer exact `pi:ollama/<id>`, then fuzzy within ollama group.
        if let Some(r) = find_pi(catalog, "ollama", id) {
            return Some(r);
        }
        return fuzzy_in_nested(catalog, "ollama", id);
    }

    if lower.starts_with("splash/") {
        let id = raw.trim_start_matches("splash/").trim_start_matches("SPLASH/");
        if let Some(r) = find_pi(catalog, "splash", id) {
            return Some(r);
        }
        return fuzzy_in_nested(catalog, "splash", id);
    }

    if lower.starts_with("local/") {
        // Historical Splash model ids were stored bare as `local/…`.
        if let Some(r) = find_pi(catalog, "splash", raw) {
            return Some(r);
        }
        return fuzzy_in_nested(catalog, "splash", raw);
    }

    None
}

/// Normalize a prefs / session label for storage when the user picks a model.
/// Legacy labels that resolve via Pi are rewritten to `pi:…`; placeholders → None.
pub fn normalize_storage_label(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || is_placeholder_model(t) {
        return None;
    }
    if parse_pi_model_ref(t).is_some() {
        // Canonicalize pi/ → pi:
        if let Some((p, m)) = parse_pi_model_ref(t) {
            return Some(pi_storage_label(&p, &m));
        }
    }
    let catalog = default_registry().list_all_models();
    if let Some(resolved) = match_label_in_catalog(&catalog, t) {
        return Some(resolved.label);
    }
    // Keep unknown non-placeholder values so we don't silently drop config.
    Some(t.to_string())
}

fn find_pi(catalog: &[AgentModel], provider: &str, model: &str) -> Option<ResolvedAgentModel> {
    let id = pi_storage_label(provider, model);
    catalog
        .iter()
        .find(|m| m.id == id && m.available)
        .map(from_catalog)
        .or_else(|| {
            // Case-insensitive / prefix match within the nested provider.
            fuzzy_in_nested(catalog, provider, model)
        })
}

fn fuzzy_in_nested(
    catalog: &[AgentModel],
    nested: &str,
    preferred: &str,
) -> Option<ResolvedAgentModel> {
    let pref = preferred.trim();
    if pref.is_empty() {
        return None;
    }
    let pref_l = pref.to_ascii_lowercase();
    let mut best: Option<&AgentModel> = None;
    for m in catalog
        .iter()
        .filter(|m| m.available && m.nested_provider.eq_ignore_ascii_case(nested))
    {
        let id_l = m.model.to_ascii_lowercase();
        let ok = id_l == pref_l
            || id_l.starts_with(&pref_l)
            || (pref_l.len() >= 4 && id_l.contains(&pref_l));
        if !ok {
            continue;
        }
        if best.map(|b| m.model.len() < b.model.len()).unwrap_or(true) {
            // Prefer shorter exact-ish matches (more specific prefix wins by length proximity).
            best = Some(m);
        }
        if id_l == pref_l {
            return Some(from_catalog(m));
        }
    }
    best.map(from_catalog)
}

fn from_catalog(m: &AgentModel) -> ResolvedAgentModel {
    ResolvedAgentModel {
        agent_id: m.agent_id.clone(),
        nested_provider: m.nested_provider.clone(),
        model: m.model.clone(),
        label: m.id.clone(),
        source: ModelSource::Discovered,
        locality: m.locality,
    }
}

/// User-facing error when no agent/model can be resolved.
pub fn no_agent_model_error() -> String {
    "无可用智能体模型：请安装并启用 Pi，运行 pi --list-models 确认模型，或在设置中选择默认模型"
        .into()
}

/// User-facing error for an explicit override that is not in the catalog.
pub fn unavailable_override_error(label: &str) -> String {
    format!(
        "模型 `{label}` 不可用：请确认 Pi 已安装且该模型出现在 pi --list-models 中，或改用设置中的默认模型"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::agent::pi::PiAgentProvider;
    use crate::core::agent::registry::AgentRegistry;
    use crate::core::agent::types::ModelLocality;
    use std::sync::Arc;

    fn fixture_registry(table: &str) -> (AgentRegistry, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "qb-agent-resolve-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.txt");
        std::fs::write(&path, table).unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let mut reg = AgentRegistry::new();
        reg.register(Arc::new(PiAgentProvider::new()));
        (reg, dir)
    }

    #[test]
    fn priority_override_over_prefs_over_discovered() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (reg, dir) = fixture_registry(
            "provider  model\nbailian  qwen3.8-max  128K  16K  yes  no\ndeepseek  deepseek-flash  1M  1K  yes  yes\nsplash  local/qwen4-35b-a3b  1M  32K  yes  yes\n",
        );
        let ov = resolve_agent_model_with(
            &reg,
            Some("pi:deepseek/deepseek-flash"),
            Some("pi:bailian/qwen3.8-max"),
        )
        .unwrap();
        assert_eq!(ov.source, ModelSource::Override);
        assert_eq!(ov.label, "pi:deepseek/deepseek-flash");

        let prefs = resolve_agent_model_with(&reg, None, Some("pi:bailian/qwen3.8-max")).unwrap();
        assert_eq!(prefs.source, ModelSource::Prefs);
        assert_eq!(prefs.label, "pi:bailian/qwen3.8-max");

        let disc = resolve_agent_model_with(&reg, None, Some("local/default")).unwrap();
        assert_eq!(disc.source, ModelSource::Discovered);
        assert!(disc.label.starts_with("pi:"));

        let missing = resolve_agent_model_with(&reg, Some("pi:missing/nope"), Some("pi:bailian/qwen3.8-max"));
        assert!(missing.is_none());

        let soft = resolve_agent_model_soft_with(
            &reg,
            Some("pi:missing/nope"),
            Some("pi:bailian/qwen3.8-max"),
        )
        .unwrap();
        assert_eq!(soft.source, ModelSource::Prefs);

        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_local_and_ollama_map_to_pi() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (reg, dir) = fixture_registry(
            "provider  model\nsplash  local/qwen4-35b-a3b  1M  32K  yes  yes\nollama  qwen4:35b-a3b  262K  16K  no  no\n",
        );
        let catalog = reg.list_all_models();
        let local = match_label_in_catalog(&catalog, "local/qwen4-35b-a3b").unwrap();
        assert_eq!(local.label, "pi:splash/local/qwen4-35b-a3b");
        assert_eq!(local.locality, ModelLocality::Local);

        let ollama = match_label_in_catalog(&catalog, "ollama/qwen4:35b-a3b").unwrap();
        assert_eq!(ollama.label, "pi:ollama/qwen4:35b-a3b");

        let alias = match_label_in_catalog(&catalog, "local/qwen4").unwrap();
        assert!(alias.label.contains("qwen4"));

        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalize_rewrites_legacy() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (_reg, dir) = fixture_registry(
            "provider  model\nsplash  local/qwen3.8-27b-q8  262K  32K  yes  yes\n",
        );
        let n = normalize_storage_label("local/qwen3.8-27b-q8").unwrap();
        assert_eq!(n, "pi:splash/local/qwen3.8-27b-q8");
        assert!(normalize_storage_label("local/default").is_none());
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
