//! Natural-language intent routing + automation draft (rules + optional local LLM).

mod llm;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub use llm::{
    backend_for_configured_label, candidate_backends, candidate_endpoints, chat_completion,
    chat_completion_backend, chat_completion_first, default_chat_model_label,
    effective_model_label, effective_model_source, endpoint_for_configured_label,
    extract_json_object, is_placeholder_model, list_chat_model_labels, list_llm_model_options,
    list_llm_model_options_cached, list_models_at, match_discovered_model, parse_openai_model_ids,
    parse_pi_model_ref,
    pi_chat_completion, pick_chat_model, resolve_feature_endpoint, resolve_feature_endpoint_soft,
    resolve_model_for_base, resolve_model_label, LlmEndpoint, LlmModelOption, ModelBackend,
    ModelSource, ResolvedModel,
};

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

impl IntentKind {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "tool_run" | "tool-run" | "tool" => Self::ToolRun,
            "chat" => Self::Chat,
            "reminder" => Self::Reminder,
            "automation_create" | "automation-create" | "automation" => Self::AutomationCreate,
            "tool_create" | "tool-create" => Self::ToolCreate,
            _ => Self::Unknown,
        }
    }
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

/// Rule-based intent router (local, no network).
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

    // Automation: schedule words + action intent, or explicit automation phrases.
    let schedule_word = contains_any(
        &lower,
        &[
            "自动化",
            "定时",
            "每天",
            "每周",
            "每小时",
            "工作日",
            "cron",
            "automation",
            "schedule",
            "每隔",
            "每日",
        ],
    );
    let create_word = contains_any(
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
            "检查",
            "通知",
            "提醒我检查",
        ],
    );
    if (schedule_word && create_word)
        || contains_any(
            &lower,
            &["创建自动化", "新建自动化", "定时任务", "定时执行", "自动检查"],
        )
    {
        return IntentRoute {
            kind: IntentKind::AutomationCreate,
            confidence: 0.88,
            reason: "matches automation-create phrases".into(),
            title: Some(concise_automation_title(q)),
            schedule_hint: Some(infer_cron(q)),
            prompt_draft: Some(expand_automation_prompt(q)),
        };
    }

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
            title: Some(concise_automation_title(q)),
            schedule_hint: extract_time_hint(q),
            prompt_draft: Some(q.to_string()),
        };
    }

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

    IntentRoute {
        kind: IntentKind::ToolRun,
        confidence: 0.55,
        reason: "default tool-run / search".into(),
        title: None,
        schedule_hint: None,
        prompt_draft: None,
    }
}

/// Prefer a short label; never echo the full user sentence as the name.
pub fn concise_automation_title(q: &str) -> String {
    let mut t = q.trim().to_string();
    for prefix in [
        "帮我创建一个",
        "帮我创建",
        "帮我设置",
        "帮我安排",
        "帮我做一个",
        "帮我",
        "请帮我",
        "请",
        "创建一个",
        "创建",
        "新建",
        "设置一个",
        "设置",
        "安排一个",
        "安排",
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            t = rest.trim().to_string();
            break;
        }
    }
    for suffix in ["的自动化", "自动化", "的定时任务", "定时任务"] {
        if let Some(rest) = t.strip_suffix(suffix) {
            t = rest.trim().to_string();
        }
    }
    // Prefer a compact subject: "每天 9 点检查 Splash 并通知我" → "Splash 检查"
    let lower = t.to_ascii_lowercase();
    if lower.contains("splash") {
        return "Splash 环境检查".into();
    }
    if t.contains("检查") && t.contains("通知") {
        let core = t
            .replace("每天", "")
            .replace("工作日", "")
            .replace("每小时", "")
            .replace("每周", "");
        let core = core
            .trim()
            .trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ' || c == '点')
            .trim();
        if !core.is_empty() && core.chars().count() <= 18 {
            return core.chars().take(18).collect();
        }
        return "定时检查与通知".into();
    }
    let chars: Vec<char> = t.chars().collect();
    if chars.len() > 16 {
        format!("{}…", chars.into_iter().take(16).collect::<String>())
    } else if t.is_empty() {
        "自动化".into()
    } else {
        t
    }
}

pub fn infer_cron(q: &str) -> String {
    let lower = q.to_ascii_lowercase();
    let hour = extract_hour(&lower).unwrap_or(9);
    let minute = extract_minute(&lower).unwrap_or(0);
    if lower.contains("每小时") || lower.contains("hourly") {
        return format!("{minute} * * * *");
    }
    if lower.contains("每周") || lower.contains("weekly") {
        return format!("{minute} {hour} * * 1");
    }
    if lower.contains("工作日") || lower.contains("weekday") {
        return format!("{minute} {hour} * * 1-5");
    }
    if lower.contains("每天") || lower.contains("每日") || lower.contains("daily") {
        return format!("{minute} {hour} * * *");
    }
    format!("{minute} {hour} * * 1-5")
}

fn extract_hour(lower: &str) -> Option<u32> {
    // "9 点" / "09点" / "9点"
    for (i, _) in lower.char_indices() {
        let rest = &lower[i..];
        if let Some(n) = rest
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .ok()
        {
            let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            if after.starts_with('点') || after.starts_with(":00") || after.starts_with('：') {
                if (0..24).contains(&n) {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn extract_minute(_lower: &str) -> Option<u32> {
    None
}

fn extract_time_hint(q: &str) -> Option<String> {
    let lower = q.to_ascii_lowercase();
    for pat in ["明天", "后天", "今晚", "上午", "下午", "下周", "tomorrow", "tonight"] {
        if lower.contains(pat) {
            return Some(pat.to_string());
        }
    }
    None
}

pub fn expand_automation_prompt(user: &str) -> String {
    let goal = user.trim();
    let lower = goal.to_ascii_lowercase();
    // Rules fallback: rewrite into a short executable brief (not a fixed 4-step template).
    if lower.contains("splash") {
        let notify = lower.contains("通知") || lower.contains("notify");
        return if notify {
            "检查 Splash / 本地模型服务是否可用，汇总异常；用 notify 通知用户。危险操作只提示、不静默执行。"
                .into()
        } else {
            "检查 Splash / 本地模型服务状态并汇总结果；仅使用 allowedCapabilities 内的能力。"
                .into()
        };
    }
    format!(
        "按意图执行：{goal}\n完成后用 notify 汇报；仅使用 allowedCapabilities；危险操作只提示。"
    )
}

const DRAFT_SYSTEM: &str = r#"你是 Quickbar 自动化草稿助手。根据用户一句话，判断意图并在需要时生成自动化 JSON。
只输出一个 JSON 对象，不要 Markdown，不要解释。
字段：
- kind: automation_create | chat | tool_create | reminder | tool_run
- name: 简洁中文名（≤16字），不要整句用户原话；例如「早间 Splash 环境检查」
- id: 英文短 slug（小写字母数字与连字符），例如 morning-splash-check
- cron: 5 段 cron（分 时 日 月 周），默认 Asia/Shanghai
- timezone: 默认 Asia/Shanghai
- prompt: 给执行 agent 的可执行说明（改写用户意图，含检查/通知要求，不要复制固定四条模板套话除非必要）
- allowedCapabilities: 字符串数组，从 tool:* / notify / model-status / context / history / audit.search / reminder 中选
- resultsTo: notification | panel | reminder | history | none
若不是创建自动化，kind 设为 chat/tool_create/reminder/tool_run，其它字段可省略。"#;

#[derive(Debug, Clone)]
pub struct DraftResult {
    pub value: Value,
    pub source: &'static str,
    pub warning: Option<String>,
}

/// Rule-only draft (always available).
pub fn draft_automation(query: &str) -> Value {
    draft_automation_with_model(query, None)
}

pub fn draft_automation_with_model(query: &str, preferred_model: Option<&str>) -> Value {
    let route = route_intent(query);
    draft_from_route(query, &route, "rules", preferred_model)
}

fn draft_from_route(
    query: &str,
    route: &IntentRoute,
    source: &str,
    preferred_model: Option<&str>,
) -> Value {
    let schedule = route
        .schedule_hint
        .clone()
        .unwrap_or_else(|| infer_cron(query));
    let name = route
        .title
        .clone()
        .unwrap_or_else(|| concise_automation_title(query));
    let prompt = route
        .prompt_draft
        .clone()
        .unwrap_or_else(|| expand_automation_prompt(query));
    let id_hint = crate::core::automation::sanitize_id(&format!(
        "{}-{}",
        name,
        schedule.replace(' ', "")
    ));
    let agent_model = effective_model_label(preferred_model);
    json!({
        "name": name,
        "id": id_hint,
        "prompt": prompt,
        "trigger": {
            "type": "schedule",
            "kind": "cron",
            "rrule": schedule,
            "timezone": "Asia/Shanghai"
        },
        "agent": {
            "provider": "pi",
            "model": agent_model,
            "allowedCapabilities": ["tool:*", "notify", "model-status", "context", "history", "audit.search"]
        },
        "resultsTo": "notification",
        "missedRunPolicy": "run_once_within_grace",
        "missedRunGraceMinutes": 720,
        "intent": route,
        "source": source,
        "nextRunsPreview": []
    })
}

fn apply_ai_object(
    query: &str,
    obj: &Value,
    source: &str,
    preferred_model: Option<&str>,
) -> Result<DraftResult, String> {
    let kind_str = obj
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("automation_create");
    let kind = IntentKind::parse(kind_str);
    if kind != IntentKind::AutomationCreate {
        return Err(format!("ai kind is {kind_str}, not automation"));
    }
    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| concise_automation_title(query));
    // Reject names that are basically the whole user sentence.
    let name = if name.chars().count() > 22 || name == query.trim() {
        concise_automation_title(query)
    } else {
        name
    };
    let prompt = obj
        .get("prompt")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| expand_automation_prompt(query));
    let cron = obj
        .get("cron")
        .or_else(|| obj.get("rrule"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let cron = if cron.split_whitespace().count() >= 5 {
        cron
    } else {
        infer_cron(query)
    };
    let timezone = obj
        .get("timezone")
        .and_then(|v| v.as_str())
        .unwrap_or("Asia/Shanghai");
    let caps = obj
        .get("allowedCapabilities")
        .or_else(|| obj.get("allowed_capabilities"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            vec![
                "tool:*".into(),
                "notify".into(),
                "model-status".into(),
                "context".into(),
                "history".into(),
                "audit.search".into(),
            ]
        });
    let results_to = obj
        .get("resultsTo")
        .or_else(|| obj.get("results_to"))
        .and_then(|v| v.as_str())
        .unwrap_or("notification");
    let id = obj
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| crate::core::automation::sanitize_id(s))
        .filter(|s| s.chars().filter(|c| c.is_ascii_alphanumeric()).count() >= 3)
        .unwrap_or_else(|| {
            crate::core::automation::sanitize_id(&format!("auto-{}", name.chars().take(24).collect::<String>()))
        });
    let route = IntentRoute {
        kind: IntentKind::AutomationCreate,
        confidence: 0.92,
        reason: format!("llm:{source}"),
        title: Some(name.clone()),
        schedule_hint: Some(cron.clone()),
        prompt_draft: Some(prompt.clone()),
    };
    Ok(DraftResult {
        value: json!({
            "name": name,
            "id": id,
            "prompt": prompt,
            "trigger": {
                "type": "schedule",
                "kind": "cron",
                "rrule": cron,
                "timezone": timezone
            },
            "agent": {
                "provider": "pi",
                "model": effective_model_label(preferred_model),
                "allowedCapabilities": caps
            },
            "resultsTo": results_to,
            "missedRunPolicy": "run_once_within_grace",
            "missedRunGraceMinutes": 720,
            "intent": route,
            "source": source,
            "nextRunsPreview": []
        }),
        source: "ai",
        warning: None,
    })
}

/// Try local LLM draft; on any failure return rules draft (+ optional warning).
/// `preferred_model` comes from prefs (`default_llm_model`); unavailable → discovery.
pub fn draft_automation_with_ai(query: &str, preferred_model: Option<&str>) -> DraftResult {
    let q = query.trim();
    if q.is_empty() {
        return DraftResult {
            value: draft_automation_with_model(q, preferred_model),
            source: "rules",
            warning: Some("empty query".into()),
        };
    }
    match chat_completion_first(preferred_model, DRAFT_SYSTEM, q) {
        Ok((content, label)) => match extract_json_object(&content).and_then(|obj| {
            let kind = obj
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("automation_create");
            if IntentKind::parse(kind) != IntentKind::AutomationCreate {
                return Err(format!("not automation ({kind})"));
            }
            apply_ai_object(q, &obj, &label, preferred_model)
        }) {
            Ok(mut d) => {
                d.source = "ai";
                d
            }
            Err(e) => DraftResult {
                value: draft_automation_with_model(q, preferred_model),
                source: "rules",
                warning: Some(format!("AI 草稿解析失败，已用规则：{e}")),
            },
        },
        Err(e) => DraftResult {
            value: draft_automation_with_model(q, preferred_model),
            source: "rules",
            warning: Some(format!("本地模型不可用，已用规则：{e}")),
        },
    }
}

/// Route with optional LLM refinement. Falls back to rules immediately on failure.
pub fn route_intent_with_ai(query: &str, preferred_model: Option<&str>) -> IntentRoute {
    let rules = route_intent(query);
    // Only ask the model when rules are uncertain or automation-ish — keep latency low.
    let should_ask = matches!(
        rules.kind,
        IntentKind::AutomationCreate | IntentKind::Unknown | IntentKind::ToolRun
    ) || (rules.confidence < 0.75 && !matches!(rules.kind, IntentKind::ToolCreate));
    if !should_ask {
        return rules;
    }
    let system = r#"判断用户一句话的意图。只输出 JSON：{"kind":"automation_create|chat|tool_create|reminder|tool_run","title":"可选短标题","cron":"可选5段cron","reason":"短原因"}。不要 Markdown。"#;
    match chat_completion_first(preferred_model, system, query.trim()) {
        Ok((content, label)) => {
            if let Ok(obj) = extract_json_object(&content) {
                let kind = IntentKind::parse(obj.get("kind").and_then(|v| v.as_str()).unwrap_or(""));
                if kind == IntentKind::Unknown {
                    return rules;
                }
                // Don't let a weak model force automation for clear chat/tool-create rules.
                if matches!(rules.kind, IntentKind::ToolCreate | IntentKind::Chat)
                    && kind == IntentKind::AutomationCreate
                    && rules.confidence >= 0.7
                {
                    return rules;
                }
                let title = obj
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty() && s.chars().count() <= 22);
                let cron = obj
                    .get("cron")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| s.split_whitespace().count() >= 5);
                return IntentRoute {
                    kind: kind.clone(),
                    confidence: 0.9,
                    reason: format!(
                        "llm:{label}:{}",
                        obj.get("reason")
                            .and_then(|v| v.as_str())
                            .unwrap_or("classified")
                    ),
                    title: title.or_else(|| {
                        if kind == IntentKind::AutomationCreate {
                            Some(concise_automation_title(query))
                        } else {
                            rules.title.clone()
                        }
                    }),
                    schedule_hint: cron.or(rules.schedule_hint),
                    prompt_draft: if kind == IntentKind::AutomationCreate {
                        Some(expand_automation_prompt(query))
                    } else {
                        rules.prompt_draft.clone()
                    },
                };
            }
            rules
        }
        Err(_) => rules,
    }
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
    fn routes_automation_everyday_check() {
        let r = route_intent("帮我每天 9 点检查 Splash 并通知我");
        assert_eq!(r.kind, IntentKind::AutomationCreate);
        assert!(r.schedule_hint.as_deref().unwrap_or("").contains("9"));
    }

    #[test]
    fn concise_title_not_full_sentence() {
        let t = concise_automation_title("帮我每天 9 点检查 Splash 并通知我");
        assert!(t.chars().count() <= 18);
        assert!(!t.starts_with("帮我"));
        assert!(t.to_ascii_lowercase().contains("splash") || t.contains("检查"));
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

    #[test]
    fn draft_rules_has_short_name_and_source() {
        let d = draft_automation("帮我每天 9 点检查 Splash 并通知我");
        let name = d.get("name").and_then(|v| v.as_str()).unwrap_or("");
        assert!(name.chars().count() < 40);
        assert_ne!(name, "帮我每天 9 点检查 Splash 并通知我");
        assert_eq!(d.get("source").and_then(|v| v.as_str()), Some("rules"));
    }

    #[test]
    fn ai_draft_falls_back_without_model() {
        // Rules draft always works; AI path may succeed when a local model is up.
        let rules = draft_automation("帮我每天检查 Splash");
        assert_eq!(rules.get("source").and_then(|v| v.as_str()), Some("rules"));
        let d = draft_automation_with_ai("帮我每天检查 Splash", None);
        assert!(d.value.get("name").is_some());
        if d.source == "rules" {
            assert!(d.warning.is_some());
        }
    }

    #[test]
    fn apply_ai_object_builds_draft() {
        let obj = json!({
            "kind": "automation_create",
            "name": "早间 Splash 环境检查",
            "id": "morning-splash-check",
            "cron": "0 9 * * *",
            "timezone": "Asia/Shanghai",
            "prompt": "检查 Splash 是否运行，异常则通知。",
            "allowedCapabilities": ["notify", "model-status"],
            "resultsTo": "notification"
        });
        let d = apply_ai_object("帮我每天检查 Splash", &obj, "test", None).unwrap();
        assert_eq!(d.value["name"], "早间 Splash 环境检查");
        assert_eq!(d.value["id"], "morning-splash-check");
        assert_eq!(d.value["trigger"]["rrule"], "0 9 * * *");
        assert!(d.value["prompt"].as_str().unwrap().contains("Splash"));
    }

    #[test]
    fn apply_ai_rejects_non_automation_kind() {
        let obj = json!({"kind": "chat", "name": "x"});
        assert!(apply_ai_object("hi", &obj, "test", None).is_err());
    }

    #[test]
    fn draft_prompt_not_fixed_four_steps() {
        let d = draft_automation("帮我每天 9 点检查 Splash 并通知我");
        let prompt = d.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
        assert!(!prompt.contains("执行步骤："));
        assert!(!prompt.contains("1. 用 model-status"));
        assert!(prompt.to_ascii_lowercase().contains("splash") || prompt.contains("通知"));
        let id = d.get("id").and_then(|v| v.as_str()).unwrap_or("");
        assert_ne!(id, "9-splash");
        assert!(!id.chars().next().unwrap_or(' ').is_ascii_digit());
    }

    #[test]
    fn non_automation_intent_stays_chat() {
        let r = route_intent("今天天气怎么样");
        assert_ne!(r.kind, IntentKind::AutomationCreate);
    }

    #[test]
    fn live_ai_draft_returns_short_name() {
        let d = draft_automation_with_ai("帮我每天 9 点检查 Splash 并通知我", None);
        eprintln!(
            "live draft source={} warning={:?} name={:?}",
            d.source,
            d.warning,
            d.value.get("name")
        );
        if d.source != "ai" {
            eprintln!("skip assert: no live model ({:?})", d.warning);
            return;
        }
        let name = d.value.get("name").and_then(|v| v.as_str()).unwrap_or("");
        assert!(name.chars().count() <= 18, "name too long: {name}");
        assert_ne!(name, "帮我每天 9 点检查 Splash 并通知我");
        let prompt = d.value.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
        assert!(!prompt.contains("执行步骤："));
        assert!(!prompt.contains("1. 用 model-status"));
    }
}
