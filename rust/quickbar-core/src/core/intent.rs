//! Natural-language intent routing for the Spotlight command entry.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IntentKind {
    ToolRun,
    Chat,
    Reminder,
    AutomationCreate,
    ToolCreate,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntentRoute {
    pub kind: IntentKind,
    pub confidence: f32,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_draft: Option<String>,
}

fn contains_any(hay: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| hay.contains(n))
}

/// Rule-based intent router (local, no network). Embedding/LLM can refine later.
pub fn route_intent(query: &str) -> IntentRoute {
    let q = query.trim();
    let lower = q.to_ascii_lowercase();

    if q.is_empty() {
        return IntentRoute {
            kind: IntentKind::Unknown,
            confidence: 0.0,
            reason: "empty".into(),
            title: None,
            schedule_hint: None,
            prompt_draft: None,
        };
    }

    // Tool create
    if contains_any(
        &lower,
        &[
            "创建工具",
            "做个工具",
            "写一个工具",
            "帮我做工具",
            "generate a tool",
            "create a tool",
            "new tool",
        ],
    ) || (lower.contains("用 ai") && lower.contains("工具"))
    {
        return IntentRoute {
            kind: IntentKind::ToolCreate,
            confidence: 0.9,
            reason: "matches tool-create phrases".into(),
            title: None,
            schedule_hint: None,
            prompt_draft: Some(q.to_string()),
        };
    }

    // Automation create
    if contains_any(
        &lower,
        &[
            "自动化",
            "定时",
            "每天",
            "每周",
            "每小时",
            "cron",
            "automation",
            "schedule",
            "每隔",
        ],
    ) && contains_any(
        &lower,
        &[
            "创建",
            "新建",
            "设置",
            "安排",
            "帮我",
            "做一个",
            "create",
            "make",
            "set up",
            "setup",
        ],
    ) || contains_any(&lower, &["创建自动化", "新建自动化", "定时任务", "定时执行"])
    {
        let schedule_hint = if lower.contains("每天") || lower.contains("daily") {
            Some("0 9 * * *".into())
        } else if lower.contains("工作日") || lower.contains("weekday") {
            Some("0 9 * * 1-5".into())
        } else if lower.contains("每小时") || lower.contains("hourly") {
            Some("0 * * * *".into())
        } else if lower.contains("每周") || lower.contains("weekly") {
            Some("0 9 * * 1".into())
        } else {
            Some("0 9 * * 1-5".into())
        };
        return IntentRoute {
            kind: IntentKind::AutomationCreate,
            confidence: 0.88,
            reason: "matches automation-create phrases".into(),
            title: Some(summarize_title(q)),
            schedule_hint,
            prompt_draft: Some(expand_automation_prompt(q)),
        };
    }

    // Reminder
    if contains_any(
        &lower,
        &[
            "提醒我",
            "提醒",
            "设个提醒",
            "创建提醒",
            "remind me",
            "reminder",
            "闹钟",
        ],
    ) {
        return IntentRoute {
            kind: IntentKind::Reminder,
            confidence: 0.85,
            reason: "matches reminder phrases".into(),
            title: Some(summarize_title(q)),
            schedule_hint: extract_time_hint(q),
            prompt_draft: Some(q.to_string()),
        };
    }

    // Explicit chat
    if contains_any(
        &lower,
        &[
            "聊天",
            "问问",
            "解释一下",
            "帮我写",
            "翻译",
            "总结",
            "chat",
            "ask ",
            "explain",
            "write me",
        ],
    ) || q.ends_with('?')
        || q.ends_with('？')
    {
        return IntentRoute {
            kind: IntentKind::Chat,
            confidence: 0.7,
            reason: "chat-like phrasing".into(),
            title: None,
            schedule_hint: None,
            prompt_draft: Some(q.to_string()),
        };
    }

    // Default: tool run / search (caller still searches tools)
    IntentRoute {
        kind: IntentKind::ToolRun,
        confidence: 0.55,
        reason: "default tool-run / search".into(),
        title: None,
        schedule_hint: None,
        prompt_draft: None,
    }
}

fn summarize_title(q: &str) -> String {
    let t = q.trim();
    if t.chars().count() > 28 {
        format!("{}…", t.chars().take(28).collect::<String>())
    } else {
        t.to_string()
    }
}

fn extract_time_hint(q: &str) -> Option<String> {
    let lower = q.to_ascii_lowercase();
    for pat in ["明天", "后天", "今晚", "上午", "下午", "下周", "今晚", "tomorrow", " tonight"] {
        if lower.contains(pat) {
            return Some(pat.to_string());
        }
    }
    None
}

pub fn expand_automation_prompt(user: &str) -> String {
    format!(
        "目标：{}\n\n执行要求：\n1. 先用 model-status / context 了解本地环境。\n2. 只使用 allowedCapabilities 内的能力。\n3. 完成后用 notify 告知结果与建议。\n4. 若需要确认的危险操作，改为通知用户，不要静默执行。",
        user.trim()
    )
}

/// Build an editable automation draft from natural language.
pub fn draft_automation(query: &str) -> serde_json::Value {
    let route = route_intent(query);
    let schedule = route
        .schedule_hint
        .clone()
        .unwrap_or_else(|| "0 9 * * 1-5".into());
    let name = route
        .title
        .clone()
        .unwrap_or_else(|| summarize_title(query));
    let prompt = route
        .prompt_draft
        .clone()
        .unwrap_or_else(|| expand_automation_prompt(query));
    serde_json::json!({
        "name": name,
        "prompt": prompt,
        "trigger": {
            "type": "schedule",
            "kind": "cron",
            "rrule": schedule,
            "timezone": "Asia/Shanghai"
        },
        "agent": {
            "provider": "pi",
            "model": null,
            "allowedCapabilities": ["tool:*", "notify", "model-status", "context", "history", "audit.search"]
        },
        "resultsTo": "notification",
        "missedRunPolicy": "run_once_within_grace",
        "missedRunGraceMinutes": 720,
        "intent": route,
        "nextRunsPreview": []
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_automation() {
        let r = route_intent("帮我创建一个每天早上检查 Splash 的自动化");
        assert_eq!(r.kind, IntentKind::AutomationCreate);
        assert!(r.schedule_hint.is_some());
    }

    #[test]
    fn routes_reminder() {
        let r = route_intent("提醒我明天下午开会");
        assert_eq!(r.kind, IntentKind::Reminder);
    }

    #[test]
    fn routes_tool_create() {
        let r = route_intent("用 AI 创建一个打开项目目录的工具");
        assert_eq!(r.kind, IntentKind::ToolCreate);
    }

    #[test]
    fn routes_chat() {
        let r = route_intent("解释一下什么是 RRULE？");
        assert_eq!(r.kind, IntentKind::Chat);
    }
}
