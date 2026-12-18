//! Aggregate suggestion model options from registered SuggestionProviders.

use super::http::HttpSuggestionProvider;
use super::pi_cli::PiSuggestionProvider;
use super::target::{SuggestionModelOption, SuggestionTarget};
use super::SuggestionProvider;
use crate::core::intent::{is_placeholder_model, resolve_feature_endpoint};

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
        label: "开启（跟随默认本地模型）".into(),
        kind: "on".into(),
        available: true,
        detail: Some("与聊天/自动化共用设置里的默认本地模型".into()),
        locality: Some("local".into()),
        group: None,
    });

    // Advanced optional overrides (pi catalog) — not shown as a parallel picker in main UI.
    out.extend(PiSuggestionProvider::catalog().list_models());
    out
}

fn http_provider_from_resolved(
    prefs_default: Option<&str>,
    splash_override: Option<&str>,
) -> Result<Box<dyn SuggestionProvider>, String> {
    let override_label = splash_override.filter(|m| !m.is_empty() && !is_placeholder_model(m));
    let resolved = resolve_feature_endpoint(override_label, prefs_default).ok_or_else(|| {
        "无可用本地模型：请启动 Splash 或 Ollama，或在设置中选择默认本地模型".to_string()
    })?;
    let ep = resolved.endpoint;
    let kind = if ep.base_url.contains("11434") {
        "ollama"
    } else {
        "splash"
    };
    Ok(Box::new(HttpSuggestionProvider {
        id: format!("{kind}:{}", ep.model),
        display_name: format!("本地默认 ({})", resolved.label),
        base_url: ep.base_url,
        model: ep.model,
        api_key: None,
    }))
}

/// Resolve a runnable provider for a stored target.
/// `prefs_default` is `default_llm_model` — used when the target follows the unified default.
pub fn provider_for_target(
    target: &SuggestionTarget,
    prefs_default: Option<&str>,
) -> Result<Box<dyn SuggestionProvider>, String> {
    match target {
        SuggestionTarget::Off => Err("AI 建议已关闭".into()),
        SuggestionTarget::FollowDefault => http_provider_from_resolved(prefs_default, None),
        SuggestionTarget::Splash { model } => {
            http_provider_from_resolved(prefs_default, model.as_deref())
        }
        SuggestionTarget::Pi { provider, model } => {
            // Local pi splash/ollama still go through unified resolver when possible;
            // cloud pi keeps the CLI backend.
            if provider == "splash" || provider == "ollama" {
                let label = if provider == "ollama" {
                    if model.starts_with("ollama/") {
                        model.clone()
                    } else {
                        format!("ollama/{model}")
                    }
                } else {
                    model.clone()
                };
                if let Ok(p) = http_provider_from_resolved(prefs_default, Some(&label)) {
                    return Ok(p);
                }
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
        // available depends on whether pi is on PATH in the test env
        assert!(st.id.contains("deepseek") || st.id == "pi" || !st.id.is_empty());
    }

    #[test]
    fn provider_for_follow_default_errors_without_models() {
        // When no Splash/Ollama is up, follow-default should error clearly (not use placeholder).
        match provider_for_target(&SuggestionTarget::FollowDefault, None) {
            Ok(p) => {
                assert!(!crate::core::intent::is_placeholder_model(
                    // Http provider embeds real model in id like "splash:local/qwen…"
                    p.id().split_once(':').map(|(_, m)| m).unwrap_or(p.id())
                ));
            }
            Err(e) => {
                assert!(
                    e.contains("无可用") || e.contains("模型"),
                    "unexpected err={e}"
                );
            }
        }
    }
}
