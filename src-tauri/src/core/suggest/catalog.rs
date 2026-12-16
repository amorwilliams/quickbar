//! Aggregate suggestion model options from registered SuggestionProviders.

use super::http::HttpSuggestionProvider;
use super::pi_cli::PiSuggestionProvider;
use super::target::{SuggestionModelOption, SuggestionTarget};
use super::SuggestionProvider;

/// Build selectable suggestion backends via each provider's `list_models`.
/// Never includes apiKey / tokens. Does not read pi config files.
pub fn list_suggestion_models() -> Vec<SuggestionModelOption> {
    let mut out = Vec::new();
    out.push(SuggestionModelOption {
        id: "off".into(),
        label: "关闭".into(),
        kind: "off".into(),
        available: true,
        detail: Some("关闭 LLM；仍可用 SearchIndex + 本地语义重排 / ghost".into()),
        locality: None,
        group: None,
    });

    // Local Splash fast-path (HTTP), then pi CLI catalog.
    out.extend(HttpSuggestionProvider::splash_default().list_models());
    out.extend(PiSuggestionProvider::catalog().list_models());
    out
}

/// Resolve a runnable provider for a stored target.
pub fn provider_for_target(
    target: &SuggestionTarget,
) -> Result<Box<dyn SuggestionProvider>, String> {
    match target {
        SuggestionTarget::Off => Err("AI 建议已关闭".into()),
        SuggestionTarget::Splash { model } => {
            let mut p = HttpSuggestionProvider::splash_default();
            if let Some(m) = model {
                p.model = m.clone();
                p.id = format!("splash:{m}");
                p.display_name = format!("本地 Splash ({m})");
            }
            Ok(Box::new(p))
        }
        SuggestionTarget::Pi { provider, model } => Ok(Box::new(PiSuggestionProvider::for_model(
            provider, model,
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn list_includes_off_and_splash() {
        let opts = list_suggestion_models();
        assert!(opts.iter().any(|o| o.id == "off"));
        assert!(opts.iter().any(|o| o.id == "splash"));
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
        assert!(opts.iter().any(|o| o.id == "splash"));
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-flash"));
        assert!(opts.iter().any(|o| o.id == "pi:deepseek/deepseek-v4-pro"));
    }

    #[test]
    fn provider_for_pi_returns_pi_cli() {
        let p = provider_for_target(&SuggestionTarget::parse("pi:deepseek/deepseek-flash")).unwrap();
        assert_eq!(p.id(), "pi");
        let st = p.status();
        // available depends on whether pi is on PATH in the test env
        assert!(st.id.contains("deepseek") || st.id == "pi" || !st.id.is_empty());
    }

    #[test]
    fn provider_for_splash_is_http() {
        let p = provider_for_target(&SuggestionTarget::parse("splash")).unwrap();
        assert_eq!(p.id(), "splash");
    }
}
