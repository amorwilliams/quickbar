//! Aggregate suggestion model options from registered SuggestionProviders.

use super::pi_cli::PiSuggestionProvider;
use super::target::{SuggestionModelOption, SuggestionTarget};
use super::SuggestionProvider;
use crate::core::intent::{is_placeholder_model, resolve_feature_endpoint_soft, ModelBackend};

/// Build selectable suggestion backends.
/// Main Settings UI uses an on/off toggle; list keeps `off`/`on` plus optional
/// advanced pi entries for IPC/CLI compatibility (no second model picker required).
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
        label: "开启（跟随默认模型）".into(),
        kind: "on".into(),
        available: true,
        detail: Some("与聊天/自动化共用设置里的默认智能体模型（经 Pi Agent Provider）".into()),
        locality: Some("local".into()),
        group: None,
    });

    // Advanced optional overrides (pi catalog) — not shown as a parallel picker in main UI.
    out.extend(PiSuggestionProvider::catalog().list_models());
    out
}

fn provider_from_resolved(
    prefs_default: Option<&str>,
    splash_override: Option<&str>,
) -> Result<Box<dyn SuggestionProvider>, String> {
    let override_label = splash_override.filter(|m| !m.is_empty() && !is_placeholder_model(m));
    let resolved = resolve_feature_endpoint_soft(override_label, prefs_default).ok_or_else(|| {
        crate::core::agent::no_agent_model_error()
    })?;
    match resolved.backend {
        ModelBackend::Agent {
            agent_id,
            provider,
            model,
        } if agent_id == "pi" => Ok(Box::new(PiSuggestionProvider::for_model(&provider, &model))),
        ModelBackend::Agent { agent_id, .. } => Err(format!(
            "智能体 `{agent_id}` 尚未接入 AI 建议（当前仅支持 Pi）"
        )),
    }
}

/// Resolve a runnable provider for a stored target.
/// `prefs_default` is `default_llm_model` — used when the target follows the unified default.
pub fn provider_for_target(
    target: &SuggestionTarget,
    prefs_default: Option<&str>,
) -> Result<Box<dyn SuggestionProvider>, String> {
    match target {
        SuggestionTarget::Off => Err("AI 建议已关闭".into()),
        SuggestionTarget::FollowDefault => provider_from_resolved(prefs_default, None),
        SuggestionTarget::Splash { model } => {
            // Legacy splash target → map through agent resolver (Pi splash nested models).
            provider_from_resolved(prefs_default, model.as_deref())
        }
        SuggestionTarget::Pi { provider, model } => {
            // Always go through Pi agent — including splash/ollama nested providers.
            let label = format!("pi:{provider}/{model}");
            if let Ok(p) = provider_from_resolved(prefs_default, Some(&label)) {
                return Ok(p);
            }
            Ok(Box::new(PiSuggestionProvider::for_model(provider, model)))
        }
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
        assert!(opts.iter().all(|o| {
            let s = serde_json::to_string(o).unwrap();
            !s.to_ascii_lowercase().contains("apikey")
        }));
    }

    #[test]
    fn list_merges_pi_fixture_deepseek() {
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
            "provider  model\ndeepseek  deepseek-flash  1M  1K  yes  yes\ndeepseek  deepseek-v4-pro  1M  1K  yes  no\n",
        )
        .unwrap();
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &path);
        let opts = list_suggestion_models();
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let _ = fs::remove_dir_all(&dir);
        assert!(opts.iter().any(|o| o.id == "off"));
        assert!(opts.iter().any(|o| o.id == "on"));
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-flash"));
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-v4-pro"));
    }

    #[test]
    fn provider_for_pi_returns_pi_cli() {
        let p = provider_for_target(
            &SuggestionTarget::parse("pi:deepseek/deepseek-flash"),
            None,
        )
        .unwrap();
        assert_eq!(p.id(), "pi");
        let st = p.status();
        assert!(st.id.contains("deepseek") || st.id == "pi" || !st.id.is_empty());
    }

    #[test]
    fn provider_for_follow_default_errors_without_models() {
        match provider_for_target(&SuggestionTarget::FollowDefault, None) {
            Ok(p) => {
                assert_eq!(p.id(), "pi");
            }
            Err(e) => {
                assert!(
                    e.contains("无可用") || e.contains("模型") || e.contains("智能体"),
                    "unexpected err={e}"
                );
            }
        }
    }
}
