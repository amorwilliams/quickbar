//! List suggestion model options (off / Splash / pi models) without leaking secrets.
//!
//! Sources (merged, deduped by `pi:<provider>/<model>`):
//! - `~/.pi/agent/models.json` → `providers.<id>.{name,baseUrl,apiKey,models[]}`
//! - `~/.pi/agent/models-store.json` → `<id>.models[]` (each model may carry `baseUrl`)

use super::http::HttpSuggestionProvider;
use super::target::{SuggestionModelOption, SuggestionTarget};
use super::SuggestionProvider;
use crate::core::pi::{models_json_path, models_store_json_path, resolve_config_dir};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::process::Command;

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
        group: None,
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
        group: None,
    });

    out.extend(list_pi_models());
    out
}

fn list_pi_models() -> Vec<SuggestionModelOption> {
    let (dir, _) = resolve_config_dir();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();

    // models.json first (user overrides / local ollama+splash), then models-store.json.
    for entry in collect_pi_model_entries() {
        let storage = SuggestionTarget::Pi {
            provider: entry.provider_id.clone(),
            model: entry.model_id.clone(),
        }
        .as_storage_str();
        if !seen.insert(storage.clone()) {
            continue;
        }
        // Skip coarse duplicate of the dedicated "splash" option.
        if entry.provider_id == "splash" && (entry.model_id == "local" || entry.model_id.is_empty())
        {
            continue;
        }

        let (available, detail) = probe_endpoint(&entry.base_url, &entry.provider_id);
        let source_name = entry
            .source_file
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("pi");
        out.push(SuggestionModelOption {
            id: storage,
            label: format!("{}/{}", entry.provider_label, entry.model_name),
            kind: "pi".into(),
            available,
            detail: detail.or_else(|| Some(format!("来自 {}", dir.join(source_name).display()))),
            locality: Some(infer_locality(&entry.provider_id, &entry.base_url)),
            group: Some(entry.provider_label),
        });
    }
    out
}

#[derive(Debug, Clone)]
struct PiModelEntry {
    provider_id: String,
    provider_label: String,
    model_id: String,
    model_name: String,
    base_url: String,
    source_file: std::path::PathBuf,
}

fn collect_pi_model_entries() -> Vec<PiModelEntry> {
    let mut out = Vec::new();
    out.extend(entries_from_models_json());
    out.extend(entries_from_models_store());
    out
}

fn read_json_file(path: &std::path::Path) -> Option<Value> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn entries_from_models_json() -> Vec<PiModelEntry> {
    let path = models_json_path();
    let Some(doc) = read_json_file(&path) else {
        return Vec::new();
    };
    let Some(providers) = doc.get("providers").and_then(|p| p.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (provider_id, provider) in providers {
        let Some(prov_obj) = provider.as_object() else {
            continue;
        };
        let base_url = first_str(prov_obj, &["baseUrl", "base_url"])
            .unwrap_or("")
            .trim()
            .to_string();
        let provider_label = first_str(prov_obj, &["name"])
            .unwrap_or(provider_id)
            .to_string();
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
            let model_base = model
                .get("baseUrl")
                .or_else(|| model.get("base_url"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| base_url.clone());
            out.push(PiModelEntry {
                provider_id: provider_id.clone(),
                provider_label: provider_label.clone(),
                model_id: model_id.to_string(),
                model_name: model_name.to_string(),
                base_url: model_base,
                source_file: path.clone(),
            });
        }
    }
    out
}

fn entries_from_models_store() -> Vec<PiModelEntry> {
    let path = models_store_json_path();
    let Some(doc) = read_json_file(&path) else {
        return Vec::new();
    };
    let Some(root) = doc.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (provider_id, provider) in root {
        // Skip non-provider keys if any.
        let Some(prov_obj) = provider.as_object() else {
            continue;
        };
        let models = match prov_obj.get("models").and_then(|m| m.as_array()) {
            Some(m) => m,
            None => continue,
        };
        let provider_label = first_str(prov_obj, &["name"])
            .map(|s| s.to_string())
            .unwrap_or_else(|| title_case_provider(provider_id));
        let provider_base = first_str(prov_obj, &["baseUrl", "base_url"])
            .unwrap_or("")
            .trim()
            .to_string();
        for model in models {
            let Some(model_id) = model.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            let model_name = model
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(model_id);
            let model_base = model
                .get("baseUrl")
                .or_else(|| model.get("base_url"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    if provider_base.is_empty() {
                        None
                    } else {
                        Some(provider_base.clone())
                    }
                })
                .unwrap_or_default();
            out.push(PiModelEntry {
                provider_id: provider_id.clone(),
                provider_label: provider_label.clone(),
                model_id: model_id.to_string(),
                model_name: model_name.to_string(),
                base_url: model_base,
                source_file: path.clone(),
            });
        }
    }
    out
}

fn first_str<'a>(obj: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
            return Some(s);
        }
    }
    None
}

fn title_case_provider(id: &str) -> String {
    match id {
        "deepseek" => "DeepSeek".into(),
        "openai" => "OpenAI".into(),
        "ollama" => "Ollama".into(),
        "splash" => "Splash".into(),
        _ => {
            let mut chars = id.chars();
            match chars.next() {
                Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                None => id.to_string(),
            }
        }
    }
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

fn probe_endpoint(base_url: &str, provider_id: &str) -> (bool, Option<String>) {
    if base_url.is_empty() {
        return (
            false,
            Some(format!("pi 配置中 {provider_id} 缺少 baseUrl")),
        );
    }
    (true, None)
}

/// Normalize OpenAI-compatible bases so `{base}/chat/completions` is valid.
/// DeepSeek accepts both `https://api.deepseek.com` and `.../v1`.
fn normalize_openai_base(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return trimmed;
    }
    let lower = trimmed.to_ascii_lowercase();
    // Already has an API version segment or explicit path beyond host.
    if lower.ends_with("/v1")
        || lower.contains("/v1/")
        || lower.ends_with("/openai")
        || lower.contains("/chat/completions")
    {
        return trimmed;
    }
    // Bare cloud host with no path → append /v1 (OpenAI-compatible convention).
    if let Some(after_scheme) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        if !after_scheme.contains('/') {
            return format!("{trimmed}/v1");
        }
    }
    trimmed
}

#[derive(Debug, Clone)]
struct ResolvedEndpoint {
    base_url: String,
    api_key: Option<String>,
    provider_label: String,
}

fn resolve_pi_endpoint(provider: &str, model: &str) -> Result<ResolvedEndpoint, String> {
    // Prefer models.json provider block, then models-store model row.
    if let Some(ep) = resolve_from_models_json(provider, model) {
        return Ok(ep);
    }
    if let Some(ep) = resolve_from_models_store(provider, model) {
        return Ok(ep);
    }
    Err(format!(
        "未在 models.json / models-store.json 找到 `{provider}/{model}`"
    ))
}

fn resolve_from_models_json(provider: &str, model: &str) -> Option<ResolvedEndpoint> {
    let path = models_json_path();
    let doc = read_json_file(&path)?;
    let prov = doc.pointer(&format!("/providers/{provider}"))?;
    let models = prov.get("models")?.as_array()?;
    let has_model = models
        .iter()
        .any(|m| m.get("id").and_then(|v| v.as_str()) == Some(model));
    if !has_model {
        // Provider exists but model only in store — still reuse provider baseUrl/apiKey.
        // Fall through only when we also find the model elsewhere; here require model match
        // OR allow provider-level config when model is listed in store (handled by merge below).
    }
    let base_from_model = models
        .iter()
        .find(|m| m.get("id").and_then(|v| v.as_str()) == Some(model))
        .and_then(|m| {
            m.get("baseUrl")
                .or_else(|| m.get("base_url"))
                .and_then(|v| v.as_str())
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let base_url = base_from_model.or_else(|| {
        prov.get("baseUrl")
            .or_else(|| prov.get("base_url"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    })?;
    if !has_model {
        return None;
    }
    let api_key = resolve_api_key(provider, Some(prov));
    let provider_label = prov
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(provider)
        .to_string();
    Some(ResolvedEndpoint {
        base_url: normalize_openai_base(&base_url),
        api_key,
        provider_label,
    })
}

fn resolve_from_models_store(provider: &str, model: &str) -> Option<ResolvedEndpoint> {
    let path = models_store_json_path();
    let doc = read_json_file(&path)?;
    let prov = doc.get(provider)?;
    let models = prov.get("models")?.as_array()?;
    let row = models
        .iter()
        .find(|m| m.get("id").and_then(|v| v.as_str()) == Some(model))?;
    let base_url = row
        .get("baseUrl")
        .or_else(|| row.get("base_url"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            prov.get("baseUrl")
                .or_else(|| prov.get("base_url"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })?;
    // Prefer apiKey from models.json provider block when present (even if model is store-only).
    let models_doc = read_json_file(&models_json_path());
    let models_prov = models_doc
        .as_ref()
        .and_then(|d| d.pointer(&format!("/providers/{provider}")));
    let api_key = resolve_api_key(provider, models_prov);
    let provider_label = prov
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| title_case_provider(provider));
    Some(ResolvedEndpoint {
        base_url: normalize_openai_base(&base_url),
        api_key,
        provider_label,
    })
}

/// apiKey: models.json provider.apiKey → `<PROVIDER>_API_KEY` → `pi auth print-api-key`.
/// Never logs the value.
fn resolve_api_key(provider: &str, models_prov: Option<&Value>) -> Option<String> {
    if let Some(prov) = models_prov {
        if let Some(k) = prov
            .get("apiKey")
            .or_else(|| prov.get("api_key"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            return Some(k);
        }
    }
    let env_key = format!("{}_API_KEY", provider.replace('-', "_").to_ascii_uppercase());
    if let Ok(v) = std::env::var(&env_key) {
        let t = v.trim().to_string();
        if !t.is_empty() {
            return Some(t);
        }
    }
    pi_auth_print_api_key(provider)
}

fn pi_auth_print_api_key(provider: &str) -> Option<String> {
    let output = Command::new("pi")
        .args(["auth", "print-api-key", "--provider", provider])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if s.is_empty() || s.to_ascii_lowercase().contains("error") {
        None
    } else {
        Some(s)
    }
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
            let ep = resolve_pi_endpoint(provider, model)?;
            if ep.base_url.is_empty() {
                return Err(format!("provider `{provider}` baseUrl 为空"));
            }
            if ep.api_key.as_ref().map(|s| s.is_empty()).unwrap_or(true)
                && infer_locality(provider, &ep.base_url) == "cloud"
            {
                return Err(format!(
                    "未找到 `{provider}` 的 API key（models.json / {}_API_KEY / pi auth）",
                    provider.replace('-', "_").to_ascii_uppercase()
                ));
            }
            Ok(HttpSuggestionProvider {
                id: SuggestionTarget::Pi {
                    provider: provider.clone(),
                    model: model.clone(),
                }
                .as_storage_str(),
                display_name: format!("{} · {model}", ep.provider_label),
                base_url: ep.base_url,
                model: model.clone(),
                api_key: ep.api_key,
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

    fn temp_pi_dir() -> (std::path::PathBuf, Option<String>) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("qb-suggest-models-{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let prev = std::env::var("PI_CODING_AGENT_DIR").ok();
        std::env::set_var("PI_CODING_AGENT_DIR", &dir);
        (dir, prev)
    }

    fn restore_pi_dir(dir: &std::path::Path, prev: Option<String>) {
        match prev {
            Some(v) => std::env::set_var("PI_CODING_AGENT_DIR", v),
            None => std::env::remove_var("PI_CODING_AGENT_DIR"),
        }
        let _ = fs::remove_dir_all(dir);
    }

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
        let (dir, prev) = temp_pi_dir();
        fs::write(
            dir.join("models.json"),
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
        restore_pi_dir(&dir, prev);
    }

    #[test]
    fn list_and_resolve_from_models_store_deepseek() {
        let _g = ENV_LOCK.lock().unwrap();
        let (dir, prev) = temp_pi_dir();
        fs::write(
            dir.join("models.json"),
            r#"{ "providers": { "splash": { "name": "Splash", "baseUrl": "http://127.0.0.1:11435/v1", "models": [] } } }"#,
        )
        .unwrap();
        fs::write(
            dir.join("models-store.json"),
            r#"{
  "deepseek": {
    "models": [
      {
        "id": "deepseek-flash",
        "name": "DeepSeek V4.1 Flash",
        "api": "openai-completions",
        "baseUrl": "https://api.deepseek.com",
        "provider": "deepseek"
      },
      {
        "id": "deepseek-v4-pro",
        "name": "DeepSeek V4 Pro",
        "baseUrl": "https://api.deepseek.com"
      }
    ]
  }
}"#,
        )
        .unwrap();
        std::env::set_var("DEEPSEEK_API_KEY", "test-deepseek-key");
        let listed = list_suggestion_models();
        assert!(
            listed.iter().any(|o| o.id == "pi:deepseek/deepseek-flash"),
            "missing flash: {:?}",
            listed.iter().map(|o| &o.id).collect::<Vec<_>>()
        );
        assert!(listed
            .iter()
            .any(|o| o.id == "pi:deepseek/deepseek-v4-pro"));
        let flash = listed
            .iter()
            .find(|o| o.id == "pi:deepseek/deepseek-flash")
            .unwrap();
        assert!(flash.label.contains("DeepSeek"));
        assert_eq!(flash.group.as_deref(), Some("DeepSeek"));
        let json = serde_json::to_string(&listed).unwrap();
        assert!(!json.contains("test-deepseek-key"));

        let p = provider_for_target(&SuggestionTarget::parse("pi:deepseek/deepseek-flash")).unwrap();
        assert_eq!(p.base_url, "https://api.deepseek.com/v1");
        assert_eq!(p.api_key.as_deref(), Some("test-deepseek-key"));
        assert_eq!(p.model, "deepseek-flash");

        std::env::remove_var("DEEPSEEK_API_KEY");
        restore_pi_dir(&dir, prev);
    }

    #[test]
    fn normalize_bare_host_adds_v1() {
        assert_eq!(
            normalize_openai_base("https://api.deepseek.com"),
            "https://api.deepseek.com/v1"
        );
        assert_eq!(
            normalize_openai_base("http://127.0.0.1:11435/v1"),
            "http://127.0.0.1:11435/v1"
        );
    }
}
