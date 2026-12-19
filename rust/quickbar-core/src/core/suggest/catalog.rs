//! AI suggestion generation via AgentProvider (no separate SuggestionProvider backends).
//!
//! Keeps on/off + optional advanced `pi:…` override parsing for prefs compatibility.
//! Model discovery for the advanced list comes from the agent registry.

use super::parse::parse_candidates;
use super::target::{SuggestionModelOption, SuggestionTarget};
use super::{
    is_cancelled, SuggestionCandidate, SuggestionProvider, SuggestionProviderStatus, SuggestRequest,
};
use crate::core::agent::{
    default_registry, resolve_feature_agent, AiFeature, ResolvedAgentModel,
};
use crate::core::creator::load_template;
use crate::core::logging;
use crate::core::prefs::Prefs;
use serde_json::json;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

const PROMPT_FILE: &str = "suggestion-system.md";

/// Build selectable suggestion toggle options (+ advanced pi catalog for IPC/CLI).
pub fn list_suggestion_models() -> Vec<SuggestionModelOption> {
    let mut out = Vec::new();
    out.push(SuggestionModelOption {
        id: "off".into(),
        label: "关闭".into(),
        kind: "off".into(),
        available: true,
        detail: Some("关闭 LLM 建议；仍可用 SearchIndex + 本地语义重排 / ghost".into()),
        locality: None,
        group: None,
    });
    out.push(SuggestionModelOption {
        id: "on".into(),
        label: "开启（跟随默认 / 模块覆盖）".into(),
        kind: "on".into(),
        available: true,
        detail: Some("使用智能体默认或「AI 建议」模块覆盖的模型".into()),
        locality: Some("local".into()),
        group: None,
    });
    for m in default_registry().list_all_models() {
        if out.iter().any(|o| o.id == m.id) {
            continue;
        }
        out.push(SuggestionModelOption {
            id: m.id.clone(),
            label: format!("Pi · {}", m.label),
            kind: "pi".into(),
            available: m.available,
            detail: m.detail.clone(),
            locality: Some(m.locality.as_str().into()),
            group: m.group.clone(),
        });
    }
    out
}

/// Thin adapter: SuggestionProvider trait surface for the suggest pipeline, backed by AgentProvider.
pub struct AgentSuggestAdapter {
    resolved: ResolvedAgentModel,
}

impl AgentSuggestAdapter {
    pub fn new(resolved: ResolvedAgentModel) -> Self {
        Self { resolved }
    }
}

impl SuggestionProvider for AgentSuggestAdapter {
    fn id(&self) -> &str {
        self.resolved.agent_id.as_str()
    }

    fn display_name(&self) -> &str {
        "Agent"
    }

    fn status(&self) -> SuggestionProviderStatus {
        let meta = default_registry()
            .get(&self.resolved.agent_id)
            .map(|p| p.meta());
        let available = meta.as_ref().map(|m| m.available).unwrap_or(false);
        SuggestionProviderStatus {
            id: self.resolved.label.clone(),
            display_name: format!("Pi · {}", self.resolved.pi_cli_model()),
            available,
            detail: meta.and_then(|m| m.detail),
        }
    }

    fn suggest(
        &self,
        request: &SuggestRequest,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Vec<SuggestionCandidate>, String> {
        if is_cancelled(cancel) {
            return Ok(vec![]);
        }
        let system = load_template(PROMPT_FILE)?;
        let user = super::build_suggest_user_message(request);
        logging::info(
            "suggest_agent",
            json!({
                "agent": self.resolved.agent_id,
                "model": self.resolved.label,
                "query_len": request.query.len(),
            }),
        );
        let reg = default_registry();
        let provider = reg
            .get(&self.resolved.agent_id)
            .ok_or_else(|| format!("智能体 `{}` 未注册", self.resolved.agent_id))?;
        let text = provider.complete(
            &self.resolved.nested_provider,
            &self.resolved.model,
            &system,
            &user,
            Some(cancel),
        )?;
        if is_cancelled(cancel) {
            return Ok(vec![]);
        }
        parse_candidates(&text)
    }
}

/// Resolve a runnable Agent-backed suggest adapter for a stored target + prefs.
pub fn provider_for_target(
    target: &SuggestionTarget,
    prefs: &Prefs,
) -> Result<Box<dyn SuggestionProvider>, String> {
    if target.is_off() {
        return Err("AI 建议已关闭".into());
    }
    let object = match target {
        SuggestionTarget::Off => None,
        SuggestionTarget::FollowDefault => None,
        SuggestionTarget::Splash { model } => model.as_deref(),
        SuggestionTarget::Pi { provider, model } => {
            // Advanced override stored in ai_suggestions — treat as object override.
            return Ok(Box::new(AgentSuggestAdapter::new(
                resolve_feature_agent(
                    AiFeature::Suggest,
                    Some(&format!("pi:{provider}/{model}")),
                    prefs,
                )
                .ok_or_else(crate::core::agent::no_agent_model_error)?,
            )));
        }
    };
    // Splash legacy model → object override label; else module/global via feature resolver.
    let resolved = resolve_feature_agent(AiFeature::Suggest, object, prefs)
        .ok_or_else(crate::core::agent::no_agent_model_error)?;
    Ok(Box::new(AgentSuggestAdapter::new(resolved)))
}

/// Status helper for daemon IPC.
pub fn suggest_agent_status(prefs: &Prefs) -> SuggestionProviderStatus {
    let target = super::resolved_target(prefs);
    if target.is_off() {
        return SuggestionProviderStatus {
            id: "off".into(),
            display_name: "关闭".into(),
            available: true,
            detail: Some("AI 建议已关闭".into()),
        };
    }
    match provider_for_target(&target, prefs) {
        Ok(p) => p.status(),
        Err(e) => SuggestionProviderStatus {
            id: target.as_storage_str(),
            display_name: target.as_storage_str(),
            available: false,
            detail: Some(e),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn list_includes_off_and_on() {
        let opts = list_suggestion_models();
        assert!(opts.iter().any(|o| o.id == "off"));
        assert!(opts.iter().any(|o| o.id == "on"));
    }

    #[test]
    fn list_merges_pi_fixture() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("qb-suggest-agg-{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("list.txt");
        fs::write(
            &path,
            "provider  model\ndeepseek  deepseek-flash  1M  1K  yes  yes\n",
        )
        .unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let opts = list_suggestion_models();
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = fs::remove_dir_all(&dir);
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-flash"));
    }

    #[test]
    fn provider_for_pi_override() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-sug-pi-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.txt");
        fs::write(
            &path,
            "provider  model\ndeepseek  deepseek-flash  1M  1K  yes  yes\n",
        )
        .unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let prefs = Prefs::default();
        let p = provider_for_target(
            &SuggestionTarget::parse("pi:deepseek/deepseek-flash"),
            &prefs,
        )
        .unwrap();
        assert_eq!(p.id(), "pi");
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn follow_default_errors_without_models() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev_models = std::env::var_os("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let prefs = Prefs::default();
        let err = provider_for_target(&SuggestionTarget::FollowDefault, &prefs)
            .err()
            .expect("no catalog must fail");
        match prev_models {
            Some(v) => std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", v),
            None => std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE"),
        }
        assert!(
            err.contains("无可用") || err.contains("模型") || err.contains("智能体"),
            "unexpected err={err}"
        );
    }

    #[test]
    fn follow_default_returns_agent_with_fixture() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-sug-follow-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.txt");
        fs::write(
            &path,
            "provider  model\ndeepseek  deepseek-flash  1M  1K  yes  yes\n",
        )
        .unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let prefs = Prefs::default();
        let p = provider_for_target(&SuggestionTarget::FollowDefault, &prefs).unwrap();
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(p.id(), "pi");
    }
}
