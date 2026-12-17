//! Best-effort local LLM helpers for intent / automation draft.
//! Uses OpenAI-compatible Splash (11435) then Ollama (11434). Never blocks the
//! caller on missing models — callers must fall back to rules.

use serde_json::{json, Value};
use std::time::Duration;

const CONNECT_SECS: u64 = 1;
const READ_SECS: u64 = 8;

#[derive(Debug, Clone)]
pub struct LlmEndpoint {
    pub base_url: String,
    pub model: String,
    pub label: String,
}

/// Prefer configured Splash suggestion target, then plain Splash, then Ollama.
/// Explicit `off` returns no endpoints so callers fall back to rules immediately.
pub fn candidate_endpoints(ai_suggestions: Option<&str>) -> Vec<LlmEndpoint> {
    let mut out = Vec::new();
    if let Some(s) = ai_suggestions {
        let t = crate::core::suggest::SuggestionTarget::parse(s);
        match t {
            crate::core::suggest::SuggestionTarget::Off => {
                return Vec::new();
            }
            crate::core::suggest::SuggestionTarget::Splash { model } => {
                out.push(LlmEndpoint {
                    base_url: "http://127.0.0.1:11435/v1".into(),
                    model: model.unwrap_or_else(|| "local/default".into()),
                    label: "splash".into(),
                });
            }
            crate::core::suggest::SuggestionTarget::Pi { provider, model } => {
                // Prefer local backends only for this fast draft path.
                if provider == "splash" || provider == "ollama" {
                    let base = if provider == "ollama" {
                        "http://127.0.0.1:11434/v1"
                    } else {
                        "http://127.0.0.1:11435/v1"
                    };
                    out.push(LlmEndpoint {
                        base_url: base.into(),
                        model,
                        label: format!("pi:{provider}"),
                    });
                }
            }
        }
    }
    out.push(LlmEndpoint {
        base_url: "http://127.0.0.1:11435/v1".into(),
        model: "local/default".into(),
        label: "splash-default".into(),
    });
    out.push(LlmEndpoint {
        base_url: "http://127.0.0.1:11434/v1".into(),
        model: "llama3.2".into(),
        label: "ollama-default".into(),
    });
    // Dedup by base+model
    let mut seen = std::collections::HashSet::new();
    out.retain(|e| seen.insert(format!("{}|{}", e.base_url, e.model)));
    out
}

fn chat_url(base: &str) -> String {
    format!("{}/chat/completions", base.trim_end_matches('/'))
}

fn endpoint_reachable(base: &str) -> bool {
    let url = format!("{}/models", base.trim_end_matches('/'));
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(CONNECT_SECS))
        .timeout_read(Duration::from_secs(2))
        .build();
    agent.get(&url).call().is_ok()
}

/// Non-streaming chat completion. Returns assistant text or error.
pub fn chat_completion(endpoint: &LlmEndpoint, system: &str, user: &str) -> Result<String, String> {
    if !endpoint_reachable(&endpoint.base_url) {
        return Err(format!("{} unreachable", endpoint.label));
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
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("{} json: {e}", endpoint.label))?;
    value
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("{} empty content", endpoint.label))
}

/// Try endpoints in order until one returns content.
pub fn chat_completion_first(
    ai_suggestions: Option<&str>,
    system: &str,
    user: &str,
) -> Result<(String, String), String> {
    let mut last = "no local model".to_string();
    for ep in candidate_endpoints(ai_suggestions) {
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

    #[test]
    fn extract_fenced_and_plain() {
        let v = extract_json_object("```json\n{\"a\":1}\n```").unwrap();
        assert_eq!(v["a"], 1);
        let v2 = extract_json_object("here {\"b\":2} ok").unwrap();
        assert_eq!(v2["b"], 2);
    }

    #[test]
    fn candidates_include_splash_and_ollama() {
        let eps = candidate_endpoints(Some("splash:local/qwen"));
        assert!(eps.iter().any(|e| e.base_url.contains("11435")));
        assert!(eps.iter().any(|e| e.base_url.contains("11434")));
    }

    #[test]
    fn candidates_off_is_empty() {
        assert!(candidate_endpoints(Some("off")).is_empty());
    }
}
