//! Parse LLM suggestion JSON arrays (shared by AgentProvider-backed suggest).

use super::SuggestionCandidate;
use serde_json::Value;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_fenced_and_plain() {
        let v = parse_candidates(
            "```json\n[{\"kind\":\"create_tool\",\"label\":\"x\"}]\n```",
        )
        .unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].kind, "create_tool");
        let v2 = parse_candidates("[{\"kind\":\"run_action\",\"toolId\":\"a\",\"actionId\":\"b\",\"label\":\"L\"}]")
            .unwrap();
        assert_eq!(v2[0].tool_id.as_deref(), Some("a"));
    }

    #[test]
    fn parse_automation_create() {
        let v = parse_candidates(
            r#"[{"kind":"automation_create","tool_id":"","action_id":"automation_create","label":"创建自动化：提醒","reason":"定时","confidence":0.9}]"#,
        )
        .unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].kind, "automation_create");
        assert_eq!(v[0].action_id.as_deref(), Some("automation_create"));
        assert_eq!(v[0].label, "创建自动化：提醒");
    }
}
