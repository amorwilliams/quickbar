//! Splash-backed SuggestionProvider (OpenAI-compatible chat completions).

use super::{
    is_cancelled, SuggestionCandidate, SuggestionProvider, SuggestionProviderStatus, SuggestRequest,
};
use crate::core::creator::resolve_prompts_dir;
use crate::core::logging;
use serde_json::{json, Value};
use std::fs;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_PORT: u16 = 11435;
const TIMEOUT_SECS: u64 = 8;

pub struct SplashSuggestionProvider {
    pub port: u16,
}

impl Default for SplashSuggestionProvider {
    fn default() -> Self {
        Self { port: DEFAULT_PORT }
    }
}

impl SplashSuggestionProvider {
    fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}/v1/chat/completions", self.port)
    }

    fn load_system_prompt(&self) -> String {
        if let Ok(dir) = resolve_prompts_dir() {
            let path = dir.join("suggestion-system.md");
            if let Ok(s) = fs::read_to_string(&path) {
                return s;
            }
        }
        DEFAULT_SYSTEM.to_string()
    }

    fn parse_candidates(content: &str) -> Result<Vec<SuggestionCandidate>, String> {
        let trimmed = content.trim();
        // Allow fenced JSON.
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
            });
        }
        Ok(out)
    }
}

impl SuggestionProvider for SplashSuggestionProvider {
    fn id(&self) -> &str {
        "splash"
    }

    fn display_name(&self) -> &str {
        "本地 Splash"
    }

    fn status(&self) -> SuggestionProviderStatus {
        let url = format!("http://127.0.0.1:{}/v1/models", self.port);
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(1))
            .timeout_read(Duration::from_secs(2))
            .build();
        match agent.get(&url).call() {
            Ok(_) => SuggestionProviderStatus {
                id: self.id().into(),
                display_name: self.display_name().into(),
                available: true,
                detail: None,
            },
            Err(e) => SuggestionProviderStatus {
                id: self.id().into(),
                display_name: self.display_name().into(),
                available: false,
                detail: Some(format!("Splash 不可用: {e}")),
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
        let system = self.load_system_prompt();
        let user = format!(
            "## Query\n{}\n\n## Catalog\n{}\n\n## Pinned / frequent\n{}\n\n## Recent\n{}\n\nReturn a JSON array only.",
            request.query,
            request.catalog_summary,
            request.pinned_top.join(", "),
            request.recent_actions.join(", ")
        );
        let body = json!({
            "model": "local",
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
            "suggest_splash_call",
            json!({ "query_len": request.query.len() }),
        );
        let payload = serde_json::to_string(&body).map_err(|e| e.to_string())?;
        let resp = agent
            .post(&self.endpoint())
            .set("Content-Type", "application/json")
            .send_string(&payload)
            .map_err(|e| format!("splash suggest http: {e}"))?;
        if is_cancelled(cancel) {
            return Ok(vec![]);
        }
        let text = resp
            .into_string()
            .map_err(|e| format!("splash suggest body: {e}"))?;
        let value: Value =
            serde_json::from_str(&text).map_err(|e| format!("splash suggest decode: {e}"))?;
        let content = value
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "splash suggest: empty content".to_string())?;
        Self::parse_candidates(content)
    }
}

const DEFAULT_SYSTEM: &str = r#"You suggest Quickbar Spotlight actions. Reply with a JSON array only.
Each item: {"kind":"run_action"|"create_tool"|"fill_args","toolId":"...","actionId":"...","modelId":null,"label":"...","reason":"...","confidence":0.0-1.0}
Only suggest toolId/actionId that appear in the catalog. Prefer run_action over create_tool when a close match exists. Never invent tools."#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_fenced_and_plain() {
        let raw = r#"```json
[{"kind":"run_action","toolId":"system","actionId":"mute","label":"静音","confidence":0.8}]
```"#;
        let v = SplashSuggestionProvider::parse_candidates(raw).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].tool_id.as_deref(), Some("system"));
    }
}
