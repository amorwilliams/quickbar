//! Splash-backed SuggestionProvider (OpenAI-compatible chat completions).

use super::{
    is_cancelled, SuggestionCandidate, SuggestionProvider, SuggestionProviderStatus, SuggestRequest,
};
use crate::core::creator::load_template;
use crate::core::logging;
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_PORT: u16 = 11435;
const TIMEOUT_SECS: u64 = 8;
const PROMPT_FILE: &str = "suggestion-system.md";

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

    /// Load system prompt from `prompts/suggestion-system.md` only (no in-rs fallback).
    pub fn load_system_prompt() -> Result<String, String> {
        load_template(PROMPT_FILE)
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
        let system = Self::load_system_prompt()?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn parse_fenced_and_plain() {
        let raw = r#"```json
[{"kind":"run_action","toolId":"system","actionId":"mute","label":"静音","confidence":0.8}]
```"#;
        let v = SplashSuggestionProvider::parse_candidates(raw).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].tool_id.as_deref(), Some("system"));
    }

    #[test]
    fn load_system_prompt_from_prompts_dir() {
        let _g = ENV_LOCK.lock().unwrap();
        let ok = SplashSuggestionProvider::load_system_prompt();
        assert!(
            ok.is_ok(),
            "expected prompts/suggestion-system.md via resolve: {ok:?}"
        );
        assert!(ok.unwrap().contains("JSON"));
    }

    #[test]
    fn load_system_prompt_errors_when_missing() {
        let _g = ENV_LOCK.lock().unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("qb-suggest-prompts-{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        // Empty prompts dir — no suggestion-system.md
        let prev = std::env::var("QUICKBAR_PROMPTS").ok();
        std::env::set_var("QUICKBAR_PROMPTS", &dir);
        let err = SplashSuggestionProvider::load_system_prompt().unwrap_err();
        assert!(
            err.contains("suggestion-system.md") || err.contains("missing prompt"),
            "err={err}"
        );
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_PROMPTS", v),
            None => std::env::remove_var("QUICKBAR_PROMPTS"),
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
