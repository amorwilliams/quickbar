//! List suggestion model options (off / Splash / pi models.json) without leaking secrets.

use super::http::HttpSuggestionProvider;
use super::target::{SuggestionModelOption, SuggestionTarget};
use super::SuggestionProvider;
use crate::core::pi::{models_json_path, resolve_config_dir};
use serde_json::Value;
use std::fs;

/// Build selectable suggestion backends. Never includes apiKey / tokens.
pub fn list_suggestion_models() -> Vec<SuggestionModelOption> {
    let mut out = Vec::new();
    out.push(SuggestionModelOption {
        id: "off".into(),
        label: "关闭".into(),
        kind: "off".into(),
        available: true,
        detail: Some("仅本地 SearchIndex / ghost 补全".into()),
        locality: None,
    });

    let splash = HttpSuggestionProvider::splash_default();
    let splash_st = splash.status();
    out.push(SuggestionModelOption {
        id: "splash".into(),
        label: "本地 Splash（默认）".into(),
        kind: "splash".into(),
        available: splash_st.available,
        detail: splash_st.detail.or_else(|| {
            if splash_st.available {
                Some("OpenAI 兼容 · 127.0.0.1:11435".into())
            } else {
                None
            }
        }),
        locality: Some("local".into()),
    });

    out.extend(list_pi_models());
    out
}

fn list_pi_models() -> Vec<SuggestionModelOption> {
    let path = models_json_path();
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let doc: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let Some(providers) = doc.get("providers").and_then(|p| p.as_object()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for (provider_id, provider) in providers {
        let Some(prov_obj) = provider.as_object() else {
            continue;
        };
        // Never read apiKey into option structs / logs beyond ephemeral HTTP use later.
        let base_url = prov_obj
            .get("baseUrl")
            .or_else(|| prov_obj.get("base_url"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let provider_name = prov_obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(provider_id);
        let locality = infer_locality(provider_id, &base_url);
        let models = prov_obj
            .get("models")
            .and_then(|m| m.as_array())
            .cloned()
            .unwrap_or_default();

        for model in models {
            let Some(model_id) = model.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            let model_name = model
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(model_id);
            let storage = SuggestionTarget::Pi {
                provider: provider_id.clone(),
                model: model_id.to_string(),
            }
            .as_storage_str();

            // Skip exact duplicate of the coarse "splash" option when it's the generic local entry.
            if provider_id == "splash" && (model_id == "local" || model_id.is_empty()) {
                continue;
            }

            let (available, detail) = probe_endpoint(&base_url, provider_id, model_id);
            out.push(SuggestionModelOption {
                id: storage,
                label: format!("{provider_name} · {model_name}"),
                kind: "pi".into(),
                available,
                detail: detail.or_else(|| {
                    let (dir, _) = resolve_config_dir();
                    Some(format!("来自 {}", dir.join("models.json").display()))
                }),
                locality: Some(locality.clone()),
            });
        }
    }
    out
}

fn infer_locality(provider_id: &str, base_url: &str) -> String {
    let u = base_url.to_ascii_lowercase();
    if provider_id == "splash"
        || provider_id == "ollama"
        || u.contains("127.0.0.1")
        || u.contains("localhost")
    {
        "local".into()
    } else {
        "cloud".into()
    }
}

fn probe_endpoint(base_url: &str, provider_id: &str, model_id: &str) -> (bool, Option<String>) {
    if base_url.is_empty() {
        return (
            false,
            Some(format!("pi 配置中 {provider_id} 缺少 baseUrl")),
        );
    }
    // Lightweight availability: provider object exists + baseUrl present.
    // Full HTTP probe is done when the option is selected (status / suggest).
    let _ = model_id;
    (true, None)
}

/// Resolve an HTTP provider for a stored target (loads apiKey only in memory).
pub fn provider_for_target(target: &SuggestionTarget) -> Result<HttpSuggestionProvider, String> {
    match target {
        SuggestionTarget::Off => Err("AI 建议已关闭".into()),
        SuggestionTarget::Splash { model } => {
            let mut p = HttpSuggestionProvider::splash_default();
            if let Some(m) = model {
                p.model = m.clone();
                p.id = format!("splash:{m}");
                p.display_name = format!("本地 Splash ({m})");
            }
            Ok(p)
        }
        SuggestionTarget::Pi { provider, model } => {
            let path = models_json_path();
            let raw = fs::read_to_string(&path)
                .map_err(|_| format!("未找到 pi 配置 {}", path.display()))?;
            let doc: Value = serde_json::from_str(&raw)
                .map_err(|e| format!("models.json 无效: {e}"))?;
            let prov = doc
                .pointer(&format!("/providers/{provider}"))
                .ok_or_else(|| format!("models.json 无 provider `{provider}`"))?;
            let base_url = prov
                .get("baseUrl")
                .or_else(|| prov.get("base_url"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("provider `{provider}` 缺少 baseUrl"))?
                .trim()
                .to_string();
            if base_url.is_empty() {
                return Err(format!("provider `{provider}` baseUrl 为空"));
            }
            let api_key = prov
                .get("apiKey")
                .or_else(|| prov.get("api_key"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty());
            let label = prov
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(provider);
            Ok(HttpSuggestionProvider {
                id: SuggestionTarget::Pi {
                    provider: provider.clone(),
                    model: model.clone(),
                }
                .as_storage_str(),
                display_name: format!("{label} · {model}"),
                base_url,
                model: model.clone(),
                api_key,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    static ENV_LOCK: Mutex<()> = Mutex::new(());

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
    fn provider_for_pi_reads_base_url_without_listing_key() {
        let _g = ENV_LOCK.lock().unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("qb-suggest-models-{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.json");
        fs::write(
            &path,
            r#"{
  "providers": {
    "demo": {
      "name": "Demo",
      "baseUrl": "http://127.0.0.1:9/v1",
      "apiKey": "SECRET-SHOULD-NOT-LEAK",
      "models": [{ "id": "m1", "name": "Model One" }]
    }
  }
}"#,
        )
        .unwrap();
        let prev = std::env::var("PI_CODING_AGENT_DIR").ok();
        std::env::set_var("PI_CODING_AGENT_DIR", &dir);
        let target = SuggestionTarget::parse("pi:demo/m1");
        let p = provider_for_target(&target).unwrap();
        assert_eq!(p.model, "m1");
        assert_eq!(p.base_url, "http://127.0.0.1:9/v1");
        assert_eq!(p.api_key.as_deref(), Some("SECRET-SHOULD-NOT-LEAK"));
        let listed = list_suggestion_models();
        let json = serde_json::to_string(&listed).unwrap();
        assert!(
            !json.contains("SECRET"),
            "list must not leak apiKey: {json}"
        );
        assert!(listed.iter().any(|o| o.id == "pi:demo/m1"));
        match prev {
            Some(v) => std::env::set_var("PI_CODING_AGENT_DIR", v),
            None => std::env::remove_var("PI_CODING_AGENT_DIR"),
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
