//! Best-effort local LLM helpers for intent / automation draft.
//! Uses OpenAI-compatible Splash (11435) then Ollama (11434). Never blocks the
//! caller on missing models — callers must fall back to rules.
//!
//! Model ids are discovered from `/v1/models` (and prefs). Hardcoded placeholders
//! like `local/default` / `llama3.2` are never sent as chat completion models.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

const CONNECT_SECS: u64 = 1;
/// Local 27B/35B drafts need more than a few seconds; still capped so missing
/// models fall back to rules instead of blocking the UI indefinitely.
const READ_SECS: u64 = 45;
const SPLASH_BASE: &str = "http://127.0.0.1:11435/v1";
const OLLAMA_BASE: &str = "http://127.0.0.1:11434/v1";

#[derive(Debug, Clone)]
pub struct LlmEndpoint {
    pub base_url: String,
    pub model: String,
    pub label: String,
}

/// True for legacy / unknown-default ids that must not be POSTed to the API.
pub fn is_placeholder_model(model: &str) -> bool {
    matches!(
        model.trim().to_ascii_lowercase().as_str(),
        "" | "local"
            | "local/default"
            | "default"
            | "llama3.2"
            | "llama3.2:latest"
            | "splash/local/default"
    )
}

/// Embedding / non-chat models that should not be used for draft or chat.
pub fn is_embedding_model(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.contains("embed")
        || lower.contains("bge-")
        || lower.contains("bge_")
        || lower.starts_with("bge")
        || lower.contains("nomic-embed")
        || lower.contains("minilm")
}

/// Parse OpenAI-compatible `GET /v1/models` JSON into model ids.
pub fn parse_openai_model_ids(body: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    let Some(arr) = v.get("data").and_then(|d| d.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        if let Some(id) = item.get("id").and_then(|x| x.as_str()) {
            let id = id.trim();
            if !id.is_empty() {
                out.push(id.to_string());
            }
        }
    }
    out
}

fn score_chat_model(id: &str) -> i32 {
    let lower = id.to_ascii_lowercase();
    if is_embedding_model(&lower) {
        return -1000;
    }
    let mut score = 10;
    if lower.contains("qwen4") {
        score += 50;
    } else if lower.contains("qwen3") || lower.contains("qwen") {
        score += 30;
    } else if lower.contains("llama") {
        score += 5;
    }
    if lower.contains("instruct") || lower.contains("chat") {
        score += 5;
    }
    // Prefer longer / more specific splash ids over short aliases when tied.
    score += (lower.len().min(40) as i32) / 10;
    score
}

fn normalize_preferred(preferred: &str) -> String {
    let p = preferred.trim();
    if let Some(rest) = p.strip_prefix("splash/") {
        return rest.to_string();
    }
    if let Some(rest) = p.strip_prefix("ollama/") {
        return rest.to_string();
    }
    if let Some(rest) = p.strip_prefix("ollama:") {
        return rest.to_string();
    }
    p.to_string()
}

/// Match a preferred id against discovered ids (exact, case-insensitive, or prefix/alias).
pub fn match_discovered_model(ids: &[String], preferred: &str) -> Option<String> {
    let pref = normalize_preferred(preferred);
    if pref.is_empty() || is_placeholder_model(&pref) {
        return None;
    }
    if let Some(hit) = ids.iter().find(|id| id.as_str() == pref) {
        return Some(hit.clone());
    }
    let pref_l = pref.to_ascii_lowercase();
    if let Some(hit) = ids
        .iter()
        .find(|id| id.eq_ignore_ascii_case(&pref) || id.to_ascii_lowercase() == pref_l)
    {
        return Some(hit.clone());
    }
    // Alias / short name: `local/qwen4` → `local/qwen4-35b-a3b`
    let mut best: Option<(i32, String)> = None;
    for id in ids {
        let id_l = id.to_ascii_lowercase();
        if is_embedding_model(&id_l) {
            continue;
        }
        let ok = id_l == pref_l
            || id_l.starts_with(&pref_l)
            || (pref_l.len() >= 4 && id_l.contains(&pref_l));
        if ok {
            let s = score_chat_model(id);
            if best.as_ref().map(|(bs, _)| s > *bs).unwrap_or(true) {
                best = Some((s, id.clone()));
            }
        }
    }
    best.map(|(_, id)| id)
}

/// Pick a chat-capable model from a discovered list.
/// Placeholders / empty preferred → best scored chat model.
pub fn pick_chat_model(ids: &[String], preferred: Option<&str>) -> Option<String> {
    let chat_ids: Vec<String> = ids
        .iter()
        .filter(|id| !is_embedding_model(id))
        .cloned()
        .collect();
    if chat_ids.is_empty() {
        return None;
    }
    if let Some(p) = preferred {
        if let Some(m) = match_discovered_model(&chat_ids, p) {
            return Some(m);
        }
        if !is_placeholder_model(p) {
            // Explicit model not present — do not invent a request id.
            return None;
        }
    }
    chat_ids
        .into_iter()
        .max_by_key(|id| score_chat_model(id))
}

/// GET `/v1/models` and return ids (empty / error → Err).
pub fn list_models_at(base_url: &str) -> Result<Vec<String>, String> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(CONNECT_SECS))
        .timeout_read(Duration::from_secs(2))
        .build();
    let resp = agent
        .get(&url)
        .call()
        .map_err(|e| format!("models {url}: {e}"))?;
    let text = resp
        .into_string()
        .map_err(|e| format!("models body: {e}"))?;
    let ids = parse_openai_model_ids(&text);
    if ids.is_empty() {
        Err(format!("models empty at {url}"))
    } else {
        Ok(ids)
    }
}

/// Resolve a real model id for `base_url`, or None if nothing usable.
pub fn resolve_model_for_base(base_url: &str, preferred: Option<&str>) -> Option<String> {
    let ids = list_models_at(base_url).ok()?;
    pick_chat_model(&ids, preferred)
}

fn push_endpoint(
    out: &mut Vec<LlmEndpoint>,
    base_url: &str,
    label: &str,
    preferred: Option<&str>,
) {
    if let Some(model) = resolve_model_for_base(base_url, preferred) {
        if is_placeholder_model(&model) {
            return;
        }
        out.push(LlmEndpoint {
            base_url: base_url.to_string(),
            model,
            label: label.to_string(),
        });
    }
}

fn display_label_for(base_url: &str, model_id: &str) -> String {
    if base_url.contains("11434") {
        if model_id.starts_with("ollama/") {
            model_id.to_string()
        } else {
            format!("ollama/{model_id}")
        }
    } else {
        model_id.to_string()
    }
}

/// Where a resolved model came from (highest priority wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelSource {
    /// Explicit per-session / per-automation override.
    Override,
    /// Validated prefs `default_llm_model`.
    Prefs,
    /// Dynamic Splash-then-Ollama discovery.
    Discovered,
}

/// Concrete endpoint + display label + source for any AI feature.
#[derive(Debug, Clone)]
pub struct ResolvedModel {
    pub endpoint: LlmEndpoint,
    pub label: String,
    pub source: ModelSource,
}

/// Resolve a user-facing model label to a concrete endpoint if the model is available.
/// Placeholders / empty / `local/default` → None (means “auto” / fall through).
pub fn endpoint_for_configured_label(label: &str) -> Option<LlmEndpoint> {
    let raw = label.trim();
    if raw.is_empty() || is_placeholder_model(raw) {
        return None;
    }
    let (base, kind) = if raw.starts_with("ollama/") || raw.starts_with("ollama:") {
        (OLLAMA_BASE, "ollama")
    } else {
        (SPLASH_BASE, "splash")
    };
    let pref = normalize_preferred(raw);
    let ids = list_models_at(base).ok()?;
    let model = pick_chat_model(&ids, Some(&pref))?;
    Some(LlmEndpoint {
        base_url: base.to_string(),
        model,
        label: format!("prefs:{kind}"),
    })
}

fn discovered_endpoint() -> Option<LlmEndpoint> {
    let mut out = Vec::new();
    push_endpoint(&mut out, SPLASH_BASE, "splash-discovered", None);
    push_endpoint(&mut out, OLLAMA_BASE, "ollama-discovered", None);
    out.into_iter().next()
}

/// Unified feature resolver (priority high → low):
/// 1. Explicit override (chat session / automation `agent.model`) when available
/// 2. Prefs `default_llm_model` when available (placeholders / missing → skip)
/// 3. Dynamic discovery (Splash first, then Ollama)
///
/// `local/default` is only a compatibility alias for “use effective default” and
/// never becomes a request model id.
pub fn resolve_feature_endpoint(
    explicit_override: Option<&str>,
    prefs_default: Option<&str>,
) -> Option<ResolvedModel> {
    if let Some(raw) = explicit_override {
        let t = raw.trim();
        if !t.is_empty() && !is_placeholder_model(t) {
            if let Some(ep) = endpoint_for_configured_label(t) {
                let label = display_label_for(&ep.base_url, &ep.model);
                return Some(ResolvedModel {
                    endpoint: ep,
                    label,
                    source: ModelSource::Override,
                });
            }
            // Explicit concrete id that is not currently available: do not invent.
            // Fall through so callers can still try prefs/discovery unless they
            // want hard-fail on override (automation uses resolve_model_label).
        }
    }
    if let Some(raw) = prefs_default {
        let t = raw.trim();
        if !t.is_empty() && !is_placeholder_model(t) {
            if let Some(ep) = endpoint_for_configured_label(t) {
                let label = display_label_for(&ep.base_url, &ep.model);
                return Some(ResolvedModel {
                    endpoint: ep,
                    label,
                    source: ModelSource::Prefs,
                });
            }
        }
    }
    let ep = discovered_endpoint()?;
    let label = display_label_for(&ep.base_url, &ep.model);
    Some(ResolvedModel {
        endpoint: ep,
        label,
        source: ModelSource::Discovered,
    })
}

/// Display label + source for UI / automation agent.model inheritance.
pub fn resolve_model_label(
    explicit_override: Option<&str>,
    prefs_default: Option<&str>,
) -> Option<(String, ModelSource)> {
    resolve_feature_endpoint(explicit_override, prefs_default)
        .map(|r| (r.label, r.source))
}

/// Priority: configured & available → first discovered → None.
/// Prefer [`resolve_model_label`] when an explicit override may be present.
pub fn effective_model_label(configured: Option<&str>) -> Option<String> {
    resolve_model_label(None, configured).map(|(label, _)| label)
}

/// Source string for the effective default (no explicit override).
pub fn effective_model_source(configured: Option<&str>) -> Option<&'static str> {
    resolve_model_label(None, configured).map(|(_, src)| match src {
        ModelSource::Override => "override",
        ModelSource::Prefs => "prefs",
        ModelSource::Discovered => "discovered",
    })
}

/// Settings / chat picker options from live discovery (unavailable entries omitted).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmModelOption {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

pub fn list_llm_model_options() -> Vec<LlmModelOption> {
    let mut out = Vec::new();
    out.push(LlmModelOption {
        id: String::new(),
        label: "自动（发现可用模型）".into(),
        kind: "auto".into(),
        available: true,
        detail: Some("未指定时使用第一个可用的 Splash/Ollama 模型".into()),
    });
    if let Ok(ids) = list_models_at(SPLASH_BASE) {
        for id in ids.into_iter().filter(|id| !is_embedding_model(id)) {
            out.push(LlmModelOption {
                id: id.clone(),
                label: id.clone(),
                kind: "splash".into(),
                available: true,
                detail: Some("Splash · 本地".into()),
            });
        }
    }
    if let Ok(ids) = list_models_at(OLLAMA_BASE) {
        for id in ids.into_iter().filter(|id| !is_embedding_model(id)) {
            let label = if id.starts_with("ollama/") {
                id
            } else {
                format!("ollama/{id}")
            };
            if out.iter().any(|o| o.id == label) {
                continue;
            }
            out.push(LlmModelOption {
                id: label.clone(),
                label: label.clone(),
                kind: "ollama".into(),
                available: true,
                detail: Some("Ollama · 本地".into()),
            });
        }
    }
    out
}

/// Build endpoints via the unified resolver, then remaining discovery backends.
/// `preferred_model` is typically prefs `default_llm_model` (or an explicit override).
/// Never emits placeholder model ids. Does not consult `ai_suggestions`.
pub fn candidate_endpoints(preferred_model: Option<&str>) -> Vec<LlmEndpoint> {
    let mut out = Vec::new();
    if let Some(resolved) = resolve_feature_endpoint(None, preferred_model) {
        out.push(resolved.endpoint);
    }
    // Also offer the other backend when the winner was only one side, so draft/intent
    // can soft-fail over (same Splash→Ollama order as discovery).
    push_endpoint(&mut out, SPLASH_BASE, "splash-discovered", None);
    push_endpoint(&mut out, OLLAMA_BASE, "ollama-discovered", None);
    let mut seen = std::collections::HashSet::new();
    out.retain(|e| seen.insert(format!("{}|{}", e.base_url, e.model)));
    out
}

/// Best-effort default chat model label for UI / daemon (`local/...` or `ollama/...`).
pub fn default_chat_model_label() -> Option<String> {
    if let Some(m) = resolve_model_for_base(SPLASH_BASE, None) {
        return Some(display_label_for(SPLASH_BASE, &m));
    }
    resolve_model_for_base(OLLAMA_BASE, None).map(|m| display_label_for(OLLAMA_BASE, &m))
}

/// List display ids for chat picker (Splash first, then Ollama).
pub fn list_chat_model_labels() -> Vec<String> {
    list_llm_model_options()
        .into_iter()
        .filter(|o| !o.id.is_empty())
        .map(|o| o.id)
        .collect()
}

fn chat_url(base: &str) -> String {
    format!("{}/chat/completions", base.trim_end_matches('/'))
}

/// Non-streaming chat completion. Returns assistant text or error.
pub fn chat_completion(endpoint: &LlmEndpoint, system: &str, user: &str) -> Result<String, String> {
    if is_placeholder_model(&endpoint.model) {
        return Err(format!(
            "{} refuses placeholder model {}",
            endpoint.label, endpoint.model
        ));
    }
    let body = json!({
        "model": endpoint.model,
        "temperature": 0.2,
        "max_tokens": 700,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user }
        ]
    });
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(CONNECT_SECS))
        .timeout_read(Duration::from_secs(READ_SECS))
        .build();
    let payload = serde_json::to_string(&body).map_err(|e| e.to_string())?;
    let resp = agent
        .post(&chat_url(&endpoint.base_url))
        .set("Content-Type", "application/json")
        .send_string(&payload)
        .map_err(|e| format!("{} http: {e}", endpoint.label))?;
    let text = resp
        .into_string()
        .map_err(|e| format!("{} body: {e}", endpoint.label))?;
    let value: Value =
        serde_json::from_str(&text).map_err(|e| format!("{} json: {e}", endpoint.label))?;
    value
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("{} empty content", endpoint.label))
}

/// Try endpoints in order until one returns content.
pub fn chat_completion_first(
    preferred_model: Option<&str>,
    system: &str,
    user: &str,
) -> Result<(String, String), String> {
    let mut last = "no local model".to_string();
    let endpoints = candidate_endpoints(preferred_model);
    if endpoints.is_empty() {
        return Err(last);
    }
    for ep in endpoints {
        match chat_completion(&ep, system, user) {
            Ok(content) => return Ok((content, ep.label)),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Extract a JSON object from model output (raw or fenced).
pub fn extract_json_object(content: &str) -> Result<Value, String> {
    let trimmed = content.trim();
    let slice = if let Some(start) = trimmed.find('{') {
        let end = trimmed
            .rfind('}')
            .ok_or_else(|| "no closing }".to_string())?;
        &trimmed[start..=end]
    } else {
        trimmed
    };
    serde_json::from_str(slice).map_err(|e| format!("parse json object: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn extract_fenced_and_plain() {
        let v = extract_json_object("```json\n{\"a\":1}\n```").unwrap();
        assert_eq!(v["a"], 1);
        let v2 = extract_json_object("here {\"b\":2} ok").unwrap();
        assert_eq!(v2["b"], 2);
    }

    #[test]
    fn parse_models_picks_qwen4_over_embed() {
        let body = r#"{"object":"list","data":[
            {"id":"bge-m3:latest"},
            {"id":"local/qwen3.8-27b-q8"},
            {"id":"local/qwen4-35b-a3b"}
        ]}"#;
        let ids = parse_openai_model_ids(body);
        assert_eq!(ids.len(), 3);
        let picked = pick_chat_model(&ids, None).unwrap();
        assert_eq!(picked, "local/qwen4-35b-a3b");
        assert!(is_embedding_model("bge-m3:latest"));
        assert!(!is_embedding_model("local/qwen4-35b-a3b"));
    }

    #[test]
    fn alias_local_qwen4_resolves() {
        let ids = vec![
            "local/qwen3.8-27b-q8".into(),
            "local/qwen4-35b-a3b".into(),
        ];
        assert_eq!(
            match_discovered_model(&ids, "local/qwen4").as_deref(),
            Some("local/qwen4-35b-a3b")
        );
        assert_eq!(
            pick_chat_model(&ids, Some("local/default")).as_deref(),
            Some("local/qwen4-35b-a3b")
        );
    }

    #[test]
    fn explicit_missing_model_returns_none() {
        let ids = vec!["local/qwen4-35b-a3b".into()];
        assert!(pick_chat_model(&ids, Some("local/does-not-exist")).is_none());
    }

    #[test]
    fn candidates_without_servers_may_be_empty() {
        // With no local servers this may be empty; must not panic.
        let _ = candidate_endpoints(None);
    }

    #[test]
    fn effective_model_prefers_configured_when_listed() {
        let ids = vec![
            "local/qwen3.8-27b-q8".into(),
            "local/qwen4-35b-a3b".into(),
        ];
        assert_eq!(
            pick_chat_model(&ids, Some("local/qwen3.8-27b-q8")).as_deref(),
            Some("local/qwen3.8-27b-q8")
        );
        // Unavailable concrete id → None (caller falls back to discovery pick).
        assert!(pick_chat_model(&ids, Some("local/missing-xyz")).is_none());
        // Placeholder → auto pick.
        assert_eq!(
            pick_chat_model(&ids, Some("local/default")).as_deref(),
            Some("local/qwen4-35b-a3b")
        );
    }

    #[test]
    fn placeholder_detection() {
        assert!(is_placeholder_model("local/default"));
        assert!(is_placeholder_model("llama3.2"));
        assert!(!is_placeholder_model("local/qwen4-35b-a3b"));
        assert!(!is_placeholder_model("qwen4:35b-a3b"));
    }

    #[test]
    fn resolve_rejects_placeholder_as_override() {
        // local/default is an alias, not a concrete override.
        assert!(endpoint_for_configured_label("local/default").is_none());
        assert!(endpoint_for_configured_label("").is_none());
        assert!(endpoint_for_configured_label("llama3.2").is_none());
    }

    #[test]
    fn resolve_priority_override_over_prefs_unit() {
        // Without live servers, unavailable concrete ids fall through.
        // Override that is unavailable should not invent a label.
        let none = resolve_feature_endpoint(
            Some("local/definitely-missing-xyz"),
            Some("local/also-missing-abc"),
        );
        // May be Some(discovered) if this machine has Splash/Ollama; never Override/Prefs.
        if let Some(r) = none {
            assert_eq!(r.source, ModelSource::Discovered);
            assert!(!is_placeholder_model(&r.endpoint.model));
        }
    }

    #[test]
    fn mock_v1_models_selects_qwen4() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let json = r#"{"data":[{"id":"bge-m3"},{"id":"local/qwen4-35b-a3b"}]}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
            json.len(),
            json
        );
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(response.as_bytes());
            }
        });
        let base = format!("http://{addr}/v1");
        let ids = list_models_at(&base).unwrap();
        assert!(ids.iter().any(|id| id.contains("qwen4")));
        let model = pick_chat_model(&ids, Some("local/default")).unwrap();
        assert_eq!(model, "local/qwen4-35b-a3b");
        assert!(!is_placeholder_model(&model));
    }

    #[test]
    fn chat_completion_rejects_placeholder() {
        let ep = LlmEndpoint {
            base_url: SPLASH_BASE.into(),
            model: "local/default".into(),
            label: "test".into(),
        };
        let err = chat_completion(&ep, "sys", "user").unwrap_err();
        assert!(err.contains("placeholder"));
    }

    #[test]
    fn configured_splash_pref_uses_discovery_not_hardcoded_default() {
        // Unreachable splash with explicit good id still fails discovery → no bogus local/default.
        // Using off-path: when splash configured but down, candidates may still include ollama if up.
        // Assert the helper never invents local/default without listing.
        let ids: Vec<String> = vec![];
        assert!(pick_chat_model(&ids, Some("local/default")).is_none());
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    #[test]
    fn live_discovers_ollama_qwen_not_placeholder() {
        let ids = match list_models_at(OLLAMA_BASE) {
            Ok(ids) => ids,
            Err(e) => {
                eprintln!("skip live ollama: {e}");
                return;
            }
        };
        // Hardcoded llama3.2 must not be sent; discovery picks a real chat model.
        let best = pick_chat_model(&ids, Some("llama3.2")).expect("chat model from discovery");
        assert!(!is_placeholder_model(&best));
        assert!(!ids.iter().any(|id| id == "local/default"));
        let eps = candidate_endpoints(None);
        assert!(
            eps.iter()
                .any(|e| e.base_url.contains("11434") && !is_placeholder_model(&e.model)),
            "candidates={eps:?}"
        );
        let resolved = resolve_feature_endpoint(None, Some("local/default"));
        assert!(
            resolved
                .as_ref()
                .map(|r| r.source == ModelSource::Discovered && !is_placeholder_model(&r.endpoint.model))
                .unwrap_or(true),
            "local/default must alias to discovery, got {resolved:?}"
        );
        eprintln!("live ollama picked model={best}");
    }
}
