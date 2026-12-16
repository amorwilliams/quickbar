//! OpenAI-compatible HTTP SuggestionProvider (local Splash fast path).

use super::{
    is_cancelled, SuggestionCandidate, SuggestionProvider, SuggestionProviderStatus, SuggestRequest,
};
use crate::core::creator::load_template;
use crate::core::logging;
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

const TIMEOUT_SECS: u64 = 10;
const PROMPT_FILE: &str = "suggestion-system.md";

#[derive(Debug, Clone)]
pub struct HttpSuggestionProvider {
    pub id: String,
    pub display_name: String,
    /// Base like `http://127.0.0.1:11435/v1` (no trailing slash required).
    pub base_url: String,
    pub model: String,
    /// Used for Authorization only — never logged or returned in status.
    pub api_key: Option<String>,
}

impl Default for HttpSuggestionProvider {
    fn default() -> Self {
        Self::splash_default()
    }
}

impl HttpSuggestionProvider {
    pub fn splash_default() -> Self {
        Self {
            id: "splash".into(),
            display_name: "本地 Splash".into(),
            base_url: "http://127.0.0.1:11435/v1".into(),
            model: "local".into(),
            api_key: None,
        }
    }

    pub fn load_system_prompt() -> Result<String, String> {
        load_template(PROMPT_FILE)
    }

    fn chat_url(&self) -> String {
        let base = self.base_url.trim_end_matches('/');
        format!("{base}/chat/completions")
    }

    fn models_url(&self) -> String {
        let base = self.base_url.trim_end_matches('/');
        format!("{base}/models")
    }

    pub fn parse_candidates(content: &str) -> Result<Vec<SuggestionCandidate>, String> {
        let trimmed = content.trim();
        let json_str = if let Some(start) = trimmed.find('[') {
            let end = trimmed.rfind(']').ok_or_else(|| "no JSON array".to_string())?;
            &trimmed[start..=end]
        } else {
            trimmed
        };
        let raw: Value = serde_json::from_str(json_str).map_err(|e| format!("json: {e}"))?;
        let arr = raw
            .as_array()
            .ok_or_else(|| "expected JSON array".to_string())?;
        let mut out = Vec::new();
        for item in arr {
            let kind = item
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if kind.is_empty() {
                continue;
            }
            out.push(SuggestionCandidate {
                kind,
                tool_id: item
                    .get("toolId")
                    .or_else(|| item.get("tool_id"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                action_id: item
                    .get("actionId")
                    .or_else(|| item.get("action_id"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                model_id: item
                    .get("modelId")
                    .or_else(|| item.get("model_id"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                args: item.get("args").cloned(),
                label: item
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                reason: item
                    .get("reason")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                confidence: item.get("confidence").and_then(|v| v.as_f64()),
                source: item
                    .get("source")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| Some("ai".into())),
            });
        }
        Ok(out)
    }
}

impl SuggestionProvider for HttpSuggestionProvider {
    fn id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> &str {
        &self.display_name
    }

    fn list_models(&self) -> Vec<super::SuggestionModelOption> {
        let st = self.status();
        vec![super::SuggestionModelOption {
            id: "splash".into(),
            label: "本地 Splash（默认）".into(),
            kind: "splash".into(),
            available: st.available,
            detail: st.detail.or_else(|| {
                if st.available {
                    Some("OpenAI 兼容 · 127.0.0.1:11435".into())
                } else {
                    Some("Splash 不可用时仍可选，建议会静默跳过".into())
                }
            }),
            locality: Some("local".into()),
            group: None,
        }]
    }

    fn status(&self) -> SuggestionProviderStatus {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(1))
            .timeout_read(Duration::from_secs(2))
            .build();
        let mut req = agent.get(&self.models_url());
        if let Some(key) = self.api_key.as_deref().filter(|k| !k.is_empty()) {
            req = req.set("Authorization", &format!("Bearer {key}"));
        }
        match req.call() {
            Ok(_) => SuggestionProviderStatus {
                id: self.id.clone(),
                display_name: self.display_name.clone(),
                available: true,
                detail: None,
            },
            Err(e) => SuggestionProviderStatus {
                id: self.id.clone(),
                display_name: self.display_name.clone(),
                available: false,
                detail: Some(format!("模型不可用: {e}")),
            },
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
        let system = Self::load_system_prompt()?;
        let user = format!(
            "## Query\n{}\n\n## Catalog\n{}\n\n## Pinned / frequent\n{}\n\n## Recent\n{}\n\nReturn a JSON array only.",
            request.query,
            request.catalog_summary,
            request.pinned_top.join(", "),
            request.recent_actions.join(", ")
        );
        let body = json!({
            "model": self.model,
            "temperature": 0.2,
            "max_tokens": 400,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user }
            ]
        });
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(2))
            .timeout_read(Duration::from_secs(TIMEOUT_SECS))
            .build();
        if is_cancelled(cancel) {
            return Ok(vec![]);
        }
        logging::info(
            "suggest_http_call",
            json!({
                "id": self.id,
                "model": self.model,
                "query_len": request.query.len(),
                // never log api_key / base secrets
            }),
        );
        let payload = serde_json::to_string(&body).map_err(|e| e.to_string())?;
        let mut req = agent
            .post(&self.chat_url())
            .set("Content-Type", "application/json");
        if let Some(key) = self.api_key.as_deref().filter(|k| !k.is_empty()) {
            req = req.set("Authorization", &format!("Bearer {key}"));
        }
        let resp = req
            .send_string(&payload)
            .map_err(|e| format!("suggest http: {e}"))?;
        if is_cancelled(cancel) {
            return Ok(vec![]);
        }
        let text = resp
            .into_string()
            .map_err(|e| format!("suggest body: {e}"))?;
        let value: Value =
            serde_json::from_str(&text).map_err(|e| format!("suggest decode: {e}"))?;
        let content = value
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "suggest: empty content".to_string())?;
        Self::parse_candidates(content)
    }
}

/// Prefer SplashSuggestionProvider name for tests / re-exports.
pub type SplashSuggestionProvider = HttpSuggestionProvider;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_fenced_and_plain() {
        let raw = r#"```json
[{"kind":"run_action","toolId":"system","actionId":"mute","label":"静音","confidence":0.8}]
```"#;
        let v = HttpSuggestionProvider::parse_candidates(raw).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].tool_id.as_deref(), Some("system"));
    }
}
