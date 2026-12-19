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
    route_intent_with_tools(query, None)
}

/// Rule-based router with optional installed-tools digest for capability matching.
pub fn route_intent_with_tools(query: &str, tools_catalog: Option<&str>) -> IntentRoute {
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

    // One-shot relative delay ("一分钟后告诉我…") → once automation, not chat/tool_run.
    if let Some(delay_ms) = parse_relative_delay_ms(q) {
        let at = crate::core::automation::now_ms().saturating_add(delay_ms);
        return IntentRoute {
            kind: IntentKind::AutomationCreate,
            confidence: 0.9,
            reason: "matches relative once schedule".into(),
            title: Some(concise_automation_title(q)),
            schedule_hint: Some(format!("once:{at}")),
            prompt_draft: Some(expand_automation_prompt_with_tools(q, tools_catalog)),
        };
    }

    // Automation: schedule words + action intent, or explicit automation phrases.
    // Note: 明天/今晚 alone stay on Reminder unless relative once ("N分钟后") already matched.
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
            "告诉我",
        ],
    );
    if (schedule_word && create_word)
        || contains_any(
            &lower,
            &["创建自动化", "新建自动化", "定时任务", "定时执行", "自动检查"],
        )
    {
        let schedule = infer_once_at_ms(q)
            .map(|at| format!("once:{at}"))
            .unwrap_or_else(|| infer_cron(q));
        return IntentRoute {
            kind: IntentKind::AutomationCreate,
            confidence: 0.88,
            reason: "matches automation-create phrases".into(),
            title: Some(concise_automation_title(q)),
            schedule_hint: Some(schedule),
            prompt_draft: Some(expand_automation_prompt_with_tools(q, tools_catalog)),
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
        // Relative once reminders are already handled above; absolute hints stay Reminder.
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
    if contains_any(&lower, &["纽约时间", "纽约", "new york", "nyc"])
        && contains_any(&lower, &["告诉", "通知", "提醒", "时间"])
    {
        return "纽约时间提醒".into();
    }
    if contains_any(&lower, &["洛杉矶时间", "洛杉矶", "los angeles"])
        && contains_any(&lower, &["告诉", "通知", "提醒", "时间"])
    {
        return "洛杉矶时间提醒".into();
    }
    if contains_any(&lower, &["美国时间"]) && contains_any(&lower, &["告诉", "通知", "提醒"]) {
        return "美国时间提醒".into();
    }
    // Strip relative delay prefixes for shorter titles.
    for prefix in [
        "一分钟后",
        "两分钟后",
        "二分钟后",
        "半小时后",
        "一小时后",
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            t = rest.trim().to_string();
            break;
        }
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

fn chinese_numeral_to_u64(s: &str) -> Option<u64> {
    match s.trim() {
        "半" => Some(0), // special: half unit handled by caller
        "一" | "1" => Some(1),
        "两" | "二" | "2" => Some(2),
        "三" | "3" => Some(3),
        "四" | "4" => Some(4),
        "五" | "5" => Some(5),
        "六" | "6" => Some(6),
        "七" | "7" => Some(7),
        "八" | "8" => Some(8),
        "九" | "9" => Some(9),
        "十" | "10" => Some(10),
        "十五" | "15" => Some(15),
        "二十" | "20" => Some(20),
        "三十" | "30" => Some(30),
        "四十" | "40" => Some(40),
        "五十" | "50" => Some(50),
        "六十" | "60" => Some(60),
        other => other.parse().ok(),
    }
}

/// Parse relative delays like「一分钟后」「30 秒后」「2小时后」「in 5 minutes」。
pub fn parse_relative_delay_ms(query: &str) -> Option<u64> {
    let q = query.trim();
    let lower = q.to_ascii_lowercase();

    // English: in/after N seconds|minutes|hours
    for (pat_unit, mult) in [
        ("second", 1_000u64),
        ("seconds", 1_000),
        ("minute", 60_000),
        ("minutes", 60_000),
        ("hour", 3_600_000),
        ("hours", 3_600_000),
    ] {
        for prefix in ["in ", "after "] {
            if let Some(rest) = lower.strip_prefix(prefix) {
                let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !digits.is_empty() {
                    let after_num = rest[digits.len()..].trim_start();
                    if after_num.starts_with(pat_unit) {
                        if let Ok(n) = digits.parse::<u64>() {
                            return Some(n.saturating_mul(mult));
                        }
                    }
                }
            }
        }
        // "N minutes later/from now"
        if let Some(idx) = lower.find(pat_unit) {
            let before = &lower[..idx];
            let digits: String = before
                .chars()
                .rev()
                .skip_while(|c| c.is_whitespace())
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            if !digits.is_empty() && (lower.contains("later") || lower.contains("from now")) {
                if let Ok(n) = digits.parse::<u64>() {
                    return Some(n.saturating_mul(mult));
                }
            }
        }
    }

    // Chinese: N秒/分钟/分/小时后
    let units: &[(&str, u64)] = &[
        ("秒钟后", 1_000),
        ("秒后", 1_000),
        ("分钟后", 60_000),
        ("分后", 60_000),
        ("个小时后", 3_600_000),
        ("小时后", 3_600_000),
        ("钟头后", 3_600_000),
    ];
    for (unit, mult) in units {
        if let Some(idx) = q.find(unit) {
            let before = q[..idx].trim_end();
            // Take trailing numeral token.
            let token: String = before
                .chars()
                .rev()
                .take_while(|c| {
                    c.is_ascii_digit()
                        || matches!(
                            *c,
                            '一' | '二'
                                | '两'
                                | '三'
                                | '四'
                                | '五'
                                | '六'
                                | '七'
                                | '八'
                                | '九'
                                | '十'
                                | '半'
                        )
                })
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            if token == "半" {
                return Some(mult / 2);
            }
            if let Some(n) = chinese_numeral_to_u64(&token) {
                if n > 0 {
                    return Some(n.saturating_mul(*mult));
                }
            }
        }
    }
    None
}

/// Absolute once timestamp when relative delay is present; `None` otherwise.
pub fn infer_once_at_ms(query: &str) -> Option<u64> {
    parse_relative_delay_ms(query).map(|d| crate::core::automation::now_ms().saturating_add(d))
}

fn parse_once_hint(hint: &str) -> Option<u64> {
    let h = hint.trim();
    if let Some(rest) = h.strip_prefix("once:") {
        return rest.parse().ok();
    }
    None
}

/// Match query against known tool phrases / catalog text → capability ids.
pub fn match_tool_capabilities(query: &str, tools_catalog: Option<&str>) -> Vec<String> {
    let lower = query.to_ascii_lowercase();
    let mut caps = Vec::new();
    let push = |caps: &mut Vec<String>, id: &str| {
        if !caps.iter().any(|c| c == id) {
            caps.push(id.to_string());
        }
    };

    if contains_any(&lower, &["纽约时间", "纽约", "new york", "nyc"]) {
        push(&mut caps, "tool:us-time-notify:notify-ny");
    } else if contains_any(&lower, &["洛杉矶时间", "洛杉矶", "los angeles"]) {
        push(&mut caps, "tool:us-time-notify:notify-la");
    } else if contains_any(&lower, &["美国时间", "美西时间", "美东时间"]) {
        push(&mut caps, "tool:us-time-notify:notify");
    }

    if lower.contains("splash") {
        push(&mut caps, "model-status");
        push(&mut caps, "notify");
    }

    if let Some(catalog) = tools_catalog {
        let catalog_lower = catalog.to_ascii_lowercase();
        // If catalog mentions us-time-notify and query talks about time notify, prefer tool wildcards.
        if catalog_lower.contains("us-time-notify")
            && contains_any(&lower, &["时间", "time", "通知", "告诉"])
            && caps.iter().all(|c| !c.starts_with("tool:us-time-notify"))
        {
            push(&mut caps, "tool:us-time-notify:*");
        }
    }

    if caps.is_empty() {
        caps.push("tool:*".into());
        caps.push("notify".into());
        caps.push("model-status".into());
        caps.push("context".into());
        caps.push("history".into());
        caps.push("audit.search".into());
    } else if !caps.iter().any(|c| c == "notify") {
        // Delivery fallback when resultsTo is notification/reminder.
        caps.push("notify".into());
    }
    caps
}

pub fn expand_automation_prompt(user: &str) -> String {
    expand_automation_prompt_with_tools(user, None)
}

pub fn expand_automation_prompt_with_tools(user: &str, tools_catalog: Option<&str>) -> String {
    let goal = user.trim();
    let lower = goal.to_ascii_lowercase();
    let matched = match_tool_capabilities(goal, tools_catalog);
    let tool_hint = matched
        .iter()
        .filter(|c| c.starts_with("tool:"))
        .cloned()
        .collect::<Vec<_>>();

    if contains_any(&lower, &["纽约时间", "纽约"]) && !tool_hint.is_empty() {
        return format!(
            "调用已有能力 {} 获取纽约时间，并通过通知告知用户。不要重新造工具；仅使用 allowedCapabilities。",
            tool_hint.join(" / ")
        );
    }
    if contains_any(&lower, &["洛杉矶时间", "洛杉矶"]) && !tool_hint.is_empty() {
        return format!(
            "调用已有能力 {} 获取洛杉矶时间，并通过通知告知用户。不要重新造工具；仅使用 allowedCapabilities。",
            tool_hint.join(" / ")
        );
    }
    if contains_any(&lower, &["美国时间"]) && !tool_hint.is_empty() {
        return format!(
            "调用已有能力 {} 显示美国时间，并通过通知告知用户。不要重新造工具；仅使用 allowedCapabilities。",
            tool_hint.join(" / ")
        );
    }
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
    if !tool_hint.is_empty() {
        return format!(
            "按意图执行：{goal}\n优先调用已有能力 {}；完成后用 notify 汇报；仅使用 allowedCapabilities；危险操作只提示。",
            tool_hint.join(", ")
        );
    }
    format!(
        "按意图执行：{goal}\n完成后用 notify 汇报；仅使用 allowedCapabilities；危险操作只提示。"
    )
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

fn draft_system_prompt(tools_catalog: Option<&str>, now_ms: u64, timezone: &str) -> String {
    let catalog = tools_catalog.unwrap_or(
        "## Core capabilities\n- notify, reminder, model-status, context, history, audit.search, tool:*",
    );
    format!(
        r#"你是 Quickbar「创建自动化」助手。用户已在自动化 Tab；不要做意图分类，不要返回 chat/tool_run。
只输出一个 JSON 对象，不要 Markdown，不要解释。
当前时间 unix ms = {now_ms}，时区 = {timezone}。
成功草稿字段：
- name: 简洁中文名（≤16字），不要整句用户原话
- id: 英文短 slug（小写字母数字与连字符）
- trigger: 二选一
  - 周期：{{"kind":"cron","cron":"5段cron","timezone":"{timezone}"}}（也可用顶层 cron）
  - 一次性：{{"kind":"once","at":<unix ms>}} 或 delaySeconds（相对当前时间的秒）
  「一分钟后」「30秒后」必须用 once，不要用 cron。
- timezone: 默认 {timezone}
- prompt: 给执行 agent 的可执行说明；必须引用下方已有工具能力（如 tool:us-time-notify:notify-ny），优先复用已有工具，不要发明不存在的工具
- allowedCapabilities: 字符串数组，优先 tool:<id>:<action> / tool:<id>:*，也可含 notify / model-status / context / history / audit.search / reminder
- resultsTo: notification | panel | reminder | history | none
信息不足时只输出：{{"needsClarification":"用中文问用户缺什么","source":"ai"}}
可选 kind 仅可为 automation_create（可省略）。

已安装工具与核心能力目录：
{catalog}
"#
    )
}

/// Validate a single allowedCapabilities entry against installed tools / core ids.
pub fn validate_allowed_capability_entry(entry: &str, tools: &[crate::core::registry::Tool]) -> Result<(), String> {
    let e = entry.trim();
    if e.is_empty() {
        return Err("empty capability".into());
    }
    const CORE: &[&str] = &[
        "*",
        "all",
        "notify",
        "reminder",
        "calendar",
        "model-status",
        "model-start",
        "context",
        "history",
        "audit.search",
        "tool.install",
        "tool",
        "tool:*",
    ];
    if CORE.iter().any(|c| c.eq_ignore_ascii_case(e)) {
        return Ok(());
    }
    if let Some(rest) = e.strip_prefix("tool:") {
        if rest == "*" || rest.is_empty() {
            return Ok(());
        }
        let parts: Vec<&str> = rest.splitn(2, ':').collect();
        let tool_id = parts[0];
        if tool_id.is_empty() {
            return Err(format!("invalid capability `{e}`"));
        }
        let Some(tool) = tools.iter().find(|t| t.id == tool_id) else {
            return Err(format!("unknown tool `{tool_id}` in `{e}`"));
        };
        if parts.len() == 1 || parts[1] == "*" {
            return Ok(());
        }
        let action = parts[1];
        let ok = tool.actions.iter().any(|a| a.id == action)
            || (action == "start" && !tool.models.is_empty());
        if ok {
            Ok(())
        } else {
            Err(format!("unknown action `{action}` on tool `{tool_id}`"))
        }
    } else {
        // Bare capability id from catalog
        if crate::core::capabilities::show_capability(tools, e).is_some() {
            Ok(())
        } else {
            Err(format!("unknown capability `{e}`"))
        }
    }
}

fn validate_draft_value(
    value: &Value,
    tools: &[crate::core::registry::Tool],
) -> Result<(), String> {
    let caps = value
        .get("agent")
        .and_then(|a| a.get("allowedCapabilities"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if caps.is_empty() {
        return Err("allowedCapabilities 不能为空".into());
    }
    for c in &caps {
        let Some(s) = c.as_str() else {
            return Err("allowedCapabilities 项必须是字符串".into());
        };
        validate_allowed_capability_entry(s, tools)?;
    }
    let trigger = value.get("trigger").ok_or("缺少 trigger")?;
    let kind = trigger
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if kind.eq_ignore_ascii_case("once") {
        let at = trigger
            .get("at")
            .and_then(|v| v.as_u64().or_else(|| v.as_i64().map(|i| i as u64)))
            .unwrap_or(0);
        if at == 0 {
            return Err("once trigger 需要合法 at".into());
        }
    } else if kind.eq_ignore_ascii_case("cron") || kind.eq_ignore_ascii_case("every") {
        let cron = trigger
            .get("rrule")
            .or_else(|| trigger.get("cron"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if cron.split_whitespace().count() >= 5 {
            crate::core::automation::CronExpr::parse(cron).map_err(|e| format!("非法 cron: {e}"))?;
        } else if kind.eq_ignore_ascii_case("cron") {
            return Err("cron trigger 需要 5 段表达式".into());
        }
    } else {
        return Err(format!("未知 trigger.kind `{kind}`"));
    }
    let prompt = value
        .get("prompt")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if prompt.is_empty() {
        return Err("prompt 不能为空".into());
    }
    let name = value
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if name.is_empty() {
        return Err("name 不能为空".into());
    }
    Ok(())
}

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
    draft_automation_with_model_and_tools(query, preferred_model, None)
}

pub fn draft_automation_with_model_and_tools(
    query: &str,
    preferred_model: Option<&str>,
    tools_catalog: Option<&str>,
) -> Value {
    let route = route_intent_with_tools(query, tools_catalog);
    draft_from_route(query, &route, "rules", preferred_model, tools_catalog)
}

fn draft_from_route(
    query: &str,
    route: &IntentRoute,
    source: &str,
    preferred_model: Option<&str>,
    tools_catalog: Option<&str>,
) -> Value {
    let name = route
        .title
        .clone()
        .unwrap_or_else(|| concise_automation_title(query));
    let prompt = route
        .prompt_draft
        .clone()
        .unwrap_or_else(|| expand_automation_prompt_with_tools(query, tools_catalog));
    let caps = match_tool_capabilities(query, tools_catalog);
    let once_at = route
        .schedule_hint
        .as_deref()
        .and_then(parse_once_hint)
        .or_else(|| infer_once_at_ms(query));
    let agent_model = effective_model_label(preferred_model);
    let (trigger, id_seed) = if let Some(at) = once_at {
        (
            json!({
                "type": "schedule",
                "kind": "once",
                "at": at,
                "timezone": "Asia/Shanghai",
                "nextRunAt": at
            }),
            format!("{name}-once-{at}"),
        )
    } else {
        let schedule = route
            .schedule_hint
            .clone()
            .filter(|s| parse_once_hint(s).is_none())
            .unwrap_or_else(|| infer_cron(query));
        (
            json!({
                "type": "schedule",
                "kind": "cron",
                "rrule": schedule,
                "timezone": "Asia/Shanghai"
            }),
            format!("{}-{}", name, schedule.replace(' ', "")),
        )
    };
    let id_hint = crate::core::automation::sanitize_id(&id_seed);
    json!({
        "name": name,
        "id": id_hint,
        "prompt": prompt,
        "trigger": trigger,
        "agent": {
            "provider": "pi",
            "model": agent_model,
            "allowedCapabilities": caps
        },
        "resultsTo": "notification",
        "missedRunPolicy": "run_once_within_grace",
        "missedRunGraceMinutes": 720,
        "intent": route,
        "source": source,
        "nextRunsPreview": []
    })
}

fn extract_ai_once_at(obj: &Value, query: &str, now_ms: u64) -> Option<u64> {
    let trigger = obj.get("trigger");
    let kind = trigger
        .and_then(|t| t.get("kind"))
        .and_then(|v| v.as_str())
        .or_else(|| obj.get("scheduleKind").and_then(|v| v.as_str()))
        .unwrap_or("");
    let at = trigger
        .and_then(|t| t.get("at").or_else(|| t.get("atMs")))
        .or_else(|| obj.get("at"))
        .or_else(|| obj.get("atMs"))
        .and_then(|v| v.as_u64().or_else(|| v.as_i64().map(|i| i as u64)));
    if kind.eq_ignore_ascii_case("once") {
        if let Some(at) = at {
            if at > 0 {
                return Some(at);
            }
        }
    } else if let Some(at) = at {
        // Explicit absolute once even without kind.
        if at > now_ms && at < now_ms.saturating_add(86_400_000 * 30) {
            return Some(at);
        }
    }
    let delay_secs = trigger
        .and_then(|t| t.get("delaySeconds").or_else(|| t.get("delay_seconds")))
        .or_else(|| obj.get("delaySeconds"))
        .or_else(|| obj.get("delay_seconds"))
        .and_then(|v| v.as_u64().or_else(|| v.as_i64().map(|i| i.max(0) as u64)));
    if let Some(secs) = delay_secs {
        if secs > 0 {
            return Some(now_ms.saturating_add(secs.saturating_mul(1000)));
        }
    }
    if kind.eq_ignore_ascii_case("once") || at.is_some() || delay_secs.is_some() {
        return infer_once_at_ms(query);
    }
    // Relative phrasing in the user query wins over a bad cron guess.
    infer_once_at_ms(query)
}

fn apply_ai_object(
    query: &str,
    obj: &Value,
    source: &str,
    preferred_model: Option<&str>,
    tools_catalog: Option<&str>,
) -> Result<DraftResult, String> {
    if let Some(clarify) = obj
        .get("needsClarification")
        .or_else(|| obj.get("needs_clarification"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        return Ok(DraftResult {
            value: json!({
                "needsClarification": clarify,
                "source": "ai",
            }),
            source: "ai",
            warning: None,
        });
    }
    let kind_str = obj
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("automation_create");
    let kind = IntentKind::parse(kind_str);
    if kind != IntentKind::AutomationCreate && kind != IntentKind::Unknown {
        // Tab mode never classifies away from automation; ask for clarification instead.
        return Ok(DraftResult {
            value: json!({
                "needsClarification": format!(
                    "请补充自动化的触发时间或要执行的动作（刚才模型返回了 {kind_str}）"
                ),
                "source": "ai",
            }),
            source: "ai",
            warning: None,
        });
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
        .unwrap_or_else(|| expand_automation_prompt_with_tools(query, tools_catalog));
    let now = crate::core::automation::now_ms();
    let once_at = extract_ai_once_at(obj, query, now);
    let timezone = obj
        .get("timezone")
        .or_else(|| {
            obj.get("trigger")
                .and_then(|t| t.get("timezone"))
        })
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
        .unwrap_or_else(|| match_tool_capabilities(query, tools_catalog));
    let results_to = obj
        .get("resultsTo")
        .or_else(|| obj.get("results_to"))
        .and_then(|v| v.as_str())
        .unwrap_or("notification");
    // EventKit reminder delivery falls back to notification in the executor.
    let results_to = if results_to.eq_ignore_ascii_case("reminder") {
        "notification"
    } else {
        results_to
    };
    let id = obj
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| crate::core::automation::sanitize_id(s))
        .filter(|s| s.chars().filter(|c| c.is_ascii_alphanumeric()).count() >= 3)
        .unwrap_or_else(|| {
            crate::core::automation::sanitize_id(&format!(
                "auto-{}",
                name.chars().take(24).collect::<String>()
            ))
        });
    let (trigger, schedule_hint) = if let Some(at) = once_at {
        (
            json!({
                "type": "schedule",
                "kind": "once",
                "at": at,
                "timezone": timezone,
                "nextRunAt": at
            }),
            format!("once:{at}"),
        )
    } else {
        let cron = obj
            .get("cron")
            .or_else(|| obj.get("rrule"))
            .or_else(|| {
                obj.get("trigger")
                    .and_then(|t| t.get("cron").or_else(|| t.get("rrule")))
            })
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let cron = if cron.split_whitespace().count() >= 5 {
            cron
        } else {
            infer_cron(query)
        };
        (
            json!({
                "type": "schedule",
                "kind": "cron",
                "rrule": cron,
                "timezone": timezone
            }),
            cron,
        )
    };
    let route = IntentRoute {
        kind: IntentKind::AutomationCreate,
        confidence: 0.92,
        reason: format!("llm:{source}"),
        title: Some(name.clone()),
        schedule_hint: Some(schedule_hint),
        prompt_draft: Some(prompt.clone()),
    };
    Ok(DraftResult {
        value: json!({
            "name": name,
            "id": id,
            "prompt": prompt,
            "trigger": trigger,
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

/// Tab-mode automation draft via AgentProvider. No rules/template fallback.
pub fn draft_automation_with_ai(query: &str, preferred_model: Option<&str>) -> DraftResult {
    draft_automation_tab_mode(query, preferred_model, None, &[])
}

pub fn draft_automation_with_ai_and_tools(
    query: &str,
    preferred_model: Option<&str>,
    tools_catalog: Option<&str>,
) -> DraftResult {
    draft_automation_tab_mode(query, preferred_model, tools_catalog, &[])
}

/// Automation Tab draft: always create-automation mode; validate caps/cron; repair once.
pub fn draft_automation_tab_mode(
    query: &str,
    preferred_model: Option<&str>,
    tools_catalog: Option<&str>,
    tools: &[crate::core::registry::Tool],
) -> DraftResult {
    let q = query.trim();
    if q.is_empty() {
        return DraftResult {
            value: json!({
                "needsClarification": "请描述要创建的自动化（例如：一分钟后告诉我纽约时间）",
                "source": "ai",
            }),
            source: "ai",
            warning: None,
        };
    }
    let now = crate::core::automation::now_ms();
    let timezone = local_timezone_name();
    let system = draft_system_prompt(tools_catalog, now, &timezone);
    let (content, label) = match chat_completion_first(preferred_model, &system, q) {
        Ok(v) => v,
        Err(_) => {
            return DraftResult {
                value: json!({
                    "error": "需要可用 AgentProvider/模型",
                    "source": "none",
                }),
                source: "none",
                warning: Some("no AgentProvider/model".into()),
            };
        }
    };

    let parse_and_build = |content: &str, label: &str| -> Result<DraftResult, String> {
        let obj = extract_json_object(content)?;
        apply_ai_object(q, &obj, label, preferred_model, tools_catalog)
    };

    let mut drafted = match parse_and_build(&content, &label) {
        Ok(d) => d,
        Err(e) => {
            // One repair attempt.
            let repair_user = format!(
                "上一次输出无法使用（{e}）。请只输出修正后的自动化 JSON，或 needsClarification。用户原话：{q}"
            );
            match chat_completion_first(preferred_model, &system, &repair_user) {
                Ok((fixed, label2)) => match parse_and_build(&fixed, &label2) {
                    Ok(d) => d,
                    Err(e2) => {
                        return DraftResult {
                            value: json!({
                                "error": format!("AI 草稿无效：{e2}"),
                                "source": "ai",
                            }),
                            source: "ai",
                            warning: Some(e2),
                        };
                    }
                },
                Err(_) => {
                    return DraftResult {
                        value: json!({
                            "error": format!("AI 草稿无效：{e}"),
                            "source": "ai",
                        }),
                        source: "ai",
                        warning: Some(e),
                    };
                }
            }
        }
    };

    // Clarification / error payloads skip structural validation.
    if drafted.value.get("needsClarification").is_some()
        || drafted.value.get("error").is_some()
    {
        return drafted;
    }

    if !tools.is_empty() {
        if let Err(e) = validate_draft_value(&drafted.value, tools) {
            let repair_user = format!(
                "草稿校验失败：{e}\n请修正 allowedCapabilities / trigger / prompt，只输出 JSON。用户原话：{q}\n当前草稿：{}",
                drafted.value
            );
            match chat_completion_first(preferred_model, &system, &repair_user) {
                Ok((fixed, label2)) => match parse_and_build(&fixed, &label2) {
                    Ok(d) => {
                        if d.value.get("needsClarification").is_some()
                            || d.value.get("error").is_some()
                        {
                            return d;
                        }
                        if let Err(e2) = validate_draft_value(&d.value, tools) {
                            return DraftResult {
                                value: json!({
                                    "needsClarification": format!(
                                        "草稿仍无法校验（{e2}）。请补充更具体的工具或时间"
                                    ),
                                    "source": "ai",
                                }),
                                source: "ai",
                                warning: Some(e2),
                            };
                        }
                        drafted = d;
                    }
                    Err(e2) => {
                        return DraftResult {
                            value: json!({
                                "needsClarification": format!(
                                    "草稿校验失败：{e2}"
                                ),
                                "source": "ai",
                            }),
                            source: "ai",
                            warning: Some(e2),
                        };
                    }
                },
                Err(_) => {
                    return DraftResult {
                        value: json!({
                            "needsClarification": format!("草稿校验失败：{e}"),
                            "source": "ai",
                        }),
                        source: "ai",
                        warning: Some(e),
                    };
                }
            }
        }
    }

    drafted.source = "ai";
    let _ = label;
    drafted
}

/// Route with optional LLM refinement. Falls back to rules immediately on failure.
pub fn route_intent_with_ai(query: &str, preferred_model: Option<&str>) -> IntentRoute {
    route_intent_with_ai_and_tools(query, preferred_model, None)
}

pub fn route_intent_with_ai_and_tools(
    query: &str,
    preferred_model: Option<&str>,
    tools_catalog: Option<&str>,
) -> IntentRoute {
    let rules = route_intent_with_tools(query, tools_catalog);
    // Strong rule hits for relative once schedules skip the model.
    if rules.kind == IntentKind::AutomationCreate
        && rules
            .schedule_hint
            .as_deref()
            .and_then(parse_once_hint)
            .is_some()
        && rules.confidence >= 0.88
    {
        return rules;
    }
    // Only ask the model when rules are uncertain or automation-ish — keep latency low.
    let should_ask = matches!(
        rules.kind,
        IntentKind::AutomationCreate | IntentKind::Unknown | IntentKind::ToolRun
    ) || (rules.confidence < 0.75 && !matches!(rules.kind, IntentKind::ToolCreate));
    if !should_ask {
        return rules;
    }
    let catalog = tools_catalog.unwrap_or("");
    let system = format!(
        r#"判断用户一句话的意图。只输出 JSON：{{"kind":"automation_create|chat|tool_create|reminder|tool_run","title":"可选短标题","cron":"可选5段cron","at":可选unix毫秒一次性时间,"delaySeconds":可选相对秒,"reason":"短原因"}}。
「N分钟/秒/小时后」类请求应 kind=automation_create 并用 at 或 delaySeconds。
已安装工具摘要（引用具体 tool:id:action，不要说不知道）：
{catalog}
不要 Markdown。"#
    );
    match chat_completion_first(preferred_model, &system, query.trim()) {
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
                let now = crate::core::automation::now_ms();
                let once_at = extract_ai_once_at(&obj, query, now);
                let cron = obj
                    .get("cron")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| s.split_whitespace().count() >= 5);
                let schedule_hint = once_at
                    .map(|at| format!("once:{at}"))
                    .or(cron)
                    .or(rules.schedule_hint.clone());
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
                    schedule_hint,
                    prompt_draft: if kind == IntentKind::AutomationCreate {
                        Some(expand_automation_prompt_with_tools(query, tools_catalog))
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
    fn ai_draft_errors_without_model() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev_models = std::env::var_os("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let prev_chat = std::env::var_os("QUICKBAR_PI_CHAT_FIXTURE");
        std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        std::env::remove_var("QUICKBAR_PI_CHAT_FIXTURE");
        // Rules helper still available for tests/compat; tab-mode AI path must not template.
        let rules = draft_automation("帮我每天检查 Splash");
        assert_eq!(rules.get("source").and_then(|v| v.as_str()), Some("rules"));
        let d = draft_automation_with_ai("帮我每天检查 Splash", Some("local/nonexistent-no-provider"));
        match prev_models {
            Some(v) => std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", v),
            None => std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE"),
        }
        match prev_chat {
            Some(v) => std::env::set_var("QUICKBAR_PI_CHAT_FIXTURE", v),
            None => std::env::remove_var("QUICKBAR_PI_CHAT_FIXTURE"),
        }
        assert_eq!(d.source, "none", "{d:?}");
        assert!(
            d.value
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .contains("AgentProvider"),
            "{d:?}"
        );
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
        let d = apply_ai_object("帮我每天检查 Splash", &obj, "test", None, None).unwrap();
        assert_eq!(d.value["name"], "早间 Splash 环境检查");
        assert_eq!(d.value["id"], "morning-splash-check");
        assert_eq!(d.value["trigger"]["rrule"], "0 9 * * *");
        assert!(d.value["prompt"].as_str().unwrap().contains("Splash"));
    }

    #[test]
    fn apply_ai_non_automation_kind_asks_clarification() {
        let obj = json!({"kind": "chat", "name": "x"});
        let d = apply_ai_object("hi", &obj, "test", None, None).unwrap();
        assert!(d.value.get("needsClarification").is_some());
    }

    #[test]
    fn apply_ai_needs_clarification_passthrough() {
        let obj = json!({"needsClarification": "几点执行？"});
        let d = apply_ai_object("提醒我", &obj, "test", None, None).unwrap();
        assert_eq!(
            d.value.get("needsClarification").and_then(|v| v.as_str()),
            Some("几点执行？")
        );
    }

    #[test]
    fn validate_capability_entries() {
        use crate::core::registry::{Tool, ToolAction, ToolSource, ToolType};
        use std::collections::HashMap;
        let tool = Tool {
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
            description: None,
            keywords: vec![],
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
        };
        let tools = vec![tool];
        assert!(validate_allowed_capability_entry("tool:us-time-notify:notify-ny", &tools).is_ok());
        assert!(validate_allowed_capability_entry("tool:us-time-notify:nope", &tools).is_err());
        assert!(validate_allowed_capability_entry("notify", &tools).is_ok());
    }

    #[test]
    fn apply_ai_object_once_trigger() {
        let now = crate::core::automation::now_ms();
        let at = now + 60_000;
        let obj = json!({
            "kind": "automation_create",
            "name": "纽约时间提醒",
            "id": "ny-time-remind",
            "trigger": { "kind": "once", "at": at },
            "timezone": "Asia/Shanghai",
            "prompt": "调用 tool:us-time-notify:notify-ny 告知纽约时间",
            "allowedCapabilities": ["tool:us-time-notify:notify-ny", "notify"],
            "resultsTo": "notification"
        });
        let d = apply_ai_object("一分钟后告诉我纽约时间", &obj, "test", None, None).unwrap();
        assert_eq!(d.value["trigger"]["kind"], "once");
        assert_eq!(d.value["trigger"]["at"], at);
        assert!(d.value["prompt"]
            .as_str()
            .unwrap()
            .contains("tool:us-time-notify:notify-ny"));
    }

    #[test]
    fn parse_relative_delay_chinese() {
        assert_eq!(parse_relative_delay_ms("一分钟后告诉我"), Some(60_000));
        assert_eq!(parse_relative_delay_ms("30秒后提醒我"), Some(30_000));
        assert_eq!(parse_relative_delay_ms("2小时后检查"), Some(7_200_000));
        assert_eq!(parse_relative_delay_ms("半小时后"), Some(1_800_000));
        assert_eq!(parse_relative_delay_ms("in 5 minutes"), Some(300_000));
    }

    #[test]
    fn routes_once_relative_ny_time() {
        let catalog = "- us-time-notify「美国时间通知」: notify-ny(纽约时间)";
        let r = route_intent_with_tools("一分钟后告诉我纽约时间", Some(catalog));
        assert_eq!(r.kind, IntentKind::AutomationCreate);
        let hint = r.schedule_hint.as_deref().unwrap_or("");
        assert!(hint.starts_with("once:"), "hint={hint}");
        let title = r.title.as_deref().unwrap_or("");
        assert!(title.contains("纽约"), "title={title}");
        let draft = draft_from_route(
            "一分钟后告诉我纽约时间",
            &r,
            "rules",
            None,
            Some(catalog),
        );
        assert_eq!(draft["trigger"]["kind"], "once");
        assert!(draft["trigger"]["at"].as_u64().unwrap() > 0);
        let caps = draft["agent"]["allowedCapabilities"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert!(caps.iter().any(|c| c.as_str().unwrap_or("").contains("us-time-notify")));
        let prompt = draft["prompt"].as_str().unwrap_or("");
        assert!(
            prompt.contains("us-time-notify") || prompt.contains("notify-ny"),
            "prompt={prompt}"
        );
    }

    #[test]
    fn draft_system_prompt_includes_tools() {
        let p = draft_system_prompt(
            Some("us-time-notify notify-ny"),
            1_700_000_000_000,
            "Asia/Shanghai",
        );
        assert!(p.contains("us-time-notify"));
        assert!(p.contains("once"));
        assert!(p.contains("1700000000000"));
        assert!(p.contains("Asia/Shanghai"));
        assert!(p.contains("needsClarification"));
        assert!(p.contains("创建自动化"));
        assert!(!p.contains("kind: automation_create | chat"));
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
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-ai-draft-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let models = dir.join("models.txt");
        std::fs::write(
            &models,
            "provider  model\nbailian  qwen3.8-max  128K  16K  yes  no\n",
        )
        .unwrap();
        let chat = dir.join("chat.json");
        std::fs::write(
            &chat,
            r#"{"kind":"automation_create","name":"早间检查","id":"morning-check","cron":"0 9 * * *","timezone":"Asia/Shanghai","prompt":"检查 Splash 是否运行，异常则通知。","allowedCapabilities":["notify","model-status"],"resultsTo":"notification"}"#,
        )
        .unwrap();
        let prev_models = std::env::var_os("QUICKBAR_PI_LIST_MODELS_FIXTURE");
        let prev_chat = std::env::var_os("QUICKBAR_PI_CHAT_FIXTURE");
        std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", &models);
        std::env::set_var("QUICKBAR_PI_CHAT_FIXTURE", &chat);
        let d = draft_automation_with_ai("帮我每天 9 点检查 Splash 并通知我", None);
        match prev_models {
            Some(v) => std::env::set_var("QUICKBAR_PI_LIST_MODELS_FIXTURE", v),
            None => std::env::remove_var("QUICKBAR_PI_LIST_MODELS_FIXTURE"),
        }
        match prev_chat {
            Some(v) => std::env::set_var("QUICKBAR_PI_CHAT_FIXTURE", v),
            None => std::env::remove_var("QUICKBAR_PI_CHAT_FIXTURE"),
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(d.source, "ai", "{d:?}");
        let name = d.value.get("name").and_then(|v| v.as_str()).unwrap_or("");
        assert!(name.chars().count() <= 18, "name too long: {name}");
        assert_ne!(name, "帮我每天 9 点检查 Splash 并通知我");
        let prompt = d.value.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
        assert!(!prompt.contains("执行步骤："));
        assert!(!prompt.contains("1. 用 model-status"));
    }
}
