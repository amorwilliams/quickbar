//! Chat Tab context: system prompt + compact capability catalog for Swift/Pi.

use crate::core::automation::now_ms;
use crate::core::registry::Tool;
use serde::Serialize;
use serde_json::{json, Value};

const MAX_PROMPT_CHARS: usize = 12_000;
const MAX_CAPABILITIES: usize = 48;
const MAX_ACTIONS_PER_TOOL: usize = 8;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatCapabilityAction {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatCapabilityEntry {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ChatCapabilityAction>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatContext {
    pub now_ms: u64,
    pub timezone: String,
    pub system_prompt: String,
    pub capabilities: Vec<ChatCapabilityEntry>,
}

fn local_timezone_name() -> String {
    if let Ok(tz) = std::env::var("TZ") {
        let t = tz.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    #[cfg(unix)]
    {
        if let Ok(link) = std::fs::read_link("/etc/localtime") {
            let s = link.to_string_lossy();
            if let Some(idx) = s.find("zoneinfo/") {
                let name = &s[idx + "zoneinfo/".len()..];
                if !name.is_empty() {
                    return name.to_string();
                }
            }
        }
    }
    "Asia/Shanghai".into()
}

fn truncate_chars(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        s.to_string()
    } else {
        format!(
            "{}…",
            chars.into_iter().take(max.saturating_sub(1)).collect::<String>()
        )
    }
}

/// Build deduplicated compact capabilities for chat (tools first, then core).
pub fn compact_chat_capabilities(tools: &[Tool]) -> Vec<ChatCapabilityEntry> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for tool in tools.iter().take(MAX_CAPABILITIES) {
        if !seen.insert(tool.id.clone()) {
            continue;
        }
        let mut actions: Vec<ChatCapabilityAction> = tool
            .actions
            .iter()
            .filter(|a| a.id != "start")
            .take(MAX_ACTIONS_PER_TOOL)
            .map(|a| ChatCapabilityAction {
                id: a.id.clone(),
                label: if a.label.trim().is_empty() {
                    a.id.clone()
                } else {
                    truncate_chars(&a.label, 24)
                },
            })
            .collect();
        if actions.is_empty() && !tool.models.is_empty() {
            actions.push(ChatCapabilityAction {
                id: "start".into(),
                label: "启动".into(),
            });
        }
        out.push(ChatCapabilityEntry {
            id: tool.id.clone(),
            name: truncate_chars(&tool.name, 28),
            actions,
        });
    }
    // Core readonly-ish helpers for discovery (not full catalog).
    for (id, name) in [
        ("notify", "系统通知"),
        ("model-status", "模型状态"),
        ("context", "运行上下文"),
        ("history", "历史"),
    ] {
        if seen.insert(id.to_string()) {
            out.push(ChatCapabilityEntry {
                id: id.into(),
                name: name.into(),
                actions: vec![],
            });
        }
    }
    out.truncate(MAX_CAPABILITIES);
    out
}

fn capabilities_prompt_block(caps: &[ChatCapabilityEntry]) -> String {
    let mut lines = vec!["## 可用工具 / 能力（只能引用下列真实 id）".to_string()];
    for c in caps {
        if c.actions.is_empty() {
            lines.push(format!("- {}「{}」", c.id, c.name));
        } else {
            let acts = c
                .actions
                .iter()
                .map(|a| format!("{}({})", a.id, a.label))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("- {}「{}」: {}", c.id, c.name, acts));
        }
    }
    lines.join("\n")
}

/// Build chat system prompt: role + time + capabilities + read-only + suggestion format.
pub fn build_chat_system_prompt(
    now_ms: u64,
    timezone: &str,
    caps: &[ChatCapabilityEntry],
) -> String {
    let catalog = capabilities_prompt_block(caps);
    let mut prompt = format!(
        r#"你是 Quickbar 助手。帮助用户发现并建议可用工具与自动化；你本人只读，不要声称已执行任何工具或写入。

当前时间 unix ms = {now_ms}，时区 = {timezone}。

{catalog}

## 规则
- 正常用中文回答用户问题。
- 不要假装已经运行工具或创建了自动化。
- 若建议用户可执行的动作，在回复末尾附一个 fenced block，语言标记为 quickbar-actions，内容为 JSON 数组。
- 只能引用上面目录中真实存在的 toolId / actionId；不要发明工具。
- 建议示例：

```quickbar-actions
[{{"kind":"run_tool","toolId":"us-time-notify","actionId":"notify-ny","label":"运行 美国时间通知 / 纽约时间"}},
 {{"kind":"create_automation","label":"创建自动化：一分钟后提醒纽约时间","prompt":"一分钟后告诉我纽约时间"}}]
```

- kind=run_tool 需要真实 toolId+actionId；kind=create_automation 用短 label + 原始 prompt。
- 无合适建议时不要输出 quickbar-actions 块。
"#
    );
    if prompt.chars().count() > MAX_PROMPT_CHARS {
        prompt = prompt
            .chars()
            .take(MAX_PROMPT_CHARS.saturating_sub(1))
            .collect();
        prompt.push('…');
    }
    prompt
}

pub fn build_chat_context(tools: &[Tool]) -> ChatContext {
    let now = now_ms();
    let timezone = local_timezone_name();
    let capabilities = compact_chat_capabilities(tools);
    let system_prompt = build_chat_system_prompt(now, &timezone, &capabilities);
    ChatContext {
        now_ms: now,
        timezone,
        system_prompt,
        capabilities,
    }
}

pub fn chat_context_json(tools: &[Tool]) -> Value {
    let ctx = build_chat_context(tools);
    let prefs = crate::core::prefs::Prefs::load();
    let effort = crate::core::agent::module_effort(crate::core::agent::AiFeature::Chat, &prefs);
    json!({
        "nowMs": ctx.now_ms,
        "timezone": ctx.timezone,
        "systemPrompt": ctx.system_prompt,
        "capabilities": ctx.capabilities,
        "effort": effort,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::{ToolAction, ToolSource, ToolType};
    use std::collections::HashMap;

    fn sample_tools() -> Vec<Tool> {
        vec![Tool {
            id: "us-time-notify".into(),
            name: "美国时间通知".into(),
            group: None,
            icon: None,
            tool_type: ToolType::Script,
            plugin: None,
            entry: None,
            runtime: None,
            timeout: None,
            port: None,
            binary: None,
            models_root: None,
            draft_root: None,
            served_aliases: HashMap::new(),
            description: Some("通知美国时区时间".into()),
            keywords: vec!["纽约".into()],
            aliases: vec![],
            models: vec![],
            actions: vec![ToolAction {
                id: "notify-ny".into(),
                label: "纽约时间".into(),
                command: None,
                path: None,
                url: None,
                app: None,
                model: None,
                args: vec![],
                confirm: false,
                readonly: true,
                timeout: None,
                description: None,
                keywords: vec![],
                aliases: vec![],
            }],
            source: ToolSource::Builtin,
            source_path: None,
            permissions: None,
            status: None,
        }]
    }

    #[test]
    fn prompt_contains_tool_time_and_format() {
        let tools = sample_tools();
        let caps = compact_chat_capabilities(&tools);
        let prompt = build_chat_system_prompt(1_700_000_000_000, "Asia/Shanghai", &caps);
        assert!(prompt.contains("us-time-notify"));
        assert!(prompt.contains("notify-ny"));
        assert!(prompt.contains("1700000000000"));
        assert!(prompt.contains("Asia/Shanghai"));
        assert!(prompt.contains("quickbar-actions"));
        assert!(prompt.contains("run_tool"));
        assert!(prompt.contains("create_automation"));
        assert!(prompt.contains("只读") || prompt.contains("不要声称已执行"));
    }

    #[test]
    fn json_shape() {
        let v = chat_context_json(&sample_tools());
        assert!(v.get("nowMs").and_then(|x| x.as_u64()).unwrap() > 0);
        assert!(v.get("systemPrompt").and_then(|x| x.as_str()).unwrap().contains("us-time-notify"));
        let caps = v.get("capabilities").and_then(|x| x.as_array()).unwrap();
        assert!(caps.iter().any(|c| c.get("id").and_then(|i| i.as_str()) == Some("us-time-notify")));
    }
}
