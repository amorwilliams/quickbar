//! Unified capability catalog for AI-native automation agents.
//!
//! Capabilities cover installed tools/actions, core Quickbar actions
//! (notify, reminder, model-status, tooldev, audit/history), and runtime context.

use crate::core::registry::Tool;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityKind {
    ToolAction,
    Core,
    Context,
    Workflow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capability {
    pub id: String,
    pub kind: CapabilityKind,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Whether this capability requires interactive confirmation when used
    /// outside an explicitly allowed automation scope.
    pub requires_confirmation: bool,
    pub readonly: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_schema: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityList {
    pub capabilities: Vec<Capability>,
    pub count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiGuideReport {
    pub version: String,
    pub summary: String,
    pub capability_usage: Value,
    pub cli: Value,
    pub safety: Value,
    pub capabilities_count: usize,
}

fn core_capabilities() -> Vec<Capability> {
    vec![
        Capability {
            id: "notify".into(),
            kind: CapabilityKind::Core,
            name: "系统通知".into(),
            description: "向用户发送一条 macOS 系统通知。".into(),
            tags: vec!["notify".into(), "notification".into()],
            requires_confirmation: false,
            readonly: false,
            input_schema: Some(json!({
                "type": "object",
                "required": ["title", "body"],
                "properties": {
                    "title": { "type": "string" },
                    "body": { "type": "string" }
                }
            })),
            example: Some("quickbar capability invoke notify --args '{\"title\":\"完成\",\"body\":\"检查结束\"}' --json".into()),
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "reminder".into(),
            kind: CapabilityKind::Core,
            name: "提醒事项".into(),
            description: "创建系统提醒事项（EventKit；需权限）。".into(),
            tags: vec!["reminder".into(), "eventkit".into()],
            requires_confirmation: true,
            readonly: false,
            input_schema: Some(json!({
                "type": "object",
                "required": ["title"],
                "properties": {
                    "title": { "type": "string" },
                    "notes": { "type": "string" },
                    "dueAt": { "type": "integer", "description": "unix ms" }
                }
            })),
            example: Some("quickbar capability invoke reminder --args '{\"title\":\"跟进\"}' --json".into()),
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "calendar".into(),
            kind: CapabilityKind::Core,
            name: "日历事件".into(),
            description: "创建系统日历事件（EventKit；需权限）。".into(),
            tags: vec!["calendar".into(), "eventkit".into()],
            requires_confirmation: true,
            readonly: false,
            input_schema: Some(json!({
                "type": "object",
                "required": ["title", "startAt"],
                "properties": {
                    "title": { "type": "string" },
                    "notes": { "type": "string" },
                    "startAt": { "type": "integer" },
                    "endAt": { "type": "integer" }
                }
            })),
            example: None,
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "model-status".into(),
            kind: CapabilityKind::Core,
            name: "模型状态".into(),
            description: "查询 Splash / Ollama / pi 可用性与当前模型。".into(),
            tags: vec!["model".into(), "status".into()],
            requires_confirmation: false,
            readonly: true,
            input_schema: Some(json!({ "type": "object", "properties": {} })),
            example: Some("quickbar capability invoke model-status --json".into()),
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "model-start".into(),
            kind: CapabilityKind::Core,
            name: "启动本地模型".into(),
            description: "尝试启动 Splash 或 Ollama 本地服务。".into(),
            tags: vec!["model".into(), "start".into()],
            requires_confirmation: false,
            readonly: false,
            input_schema: Some(json!({
                "type": "object",
                "properties": {
                    "target": { "type": "string", "enum": ["splash", "ollama"] }
                }
            })),
            example: Some("quickbar capability invoke model-start --args '{\"target\":\"splash\"}' --json".into()),
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "tool.create".into(),
            kind: CapabilityKind::Core,
            name: "AI 创建工具".into(),
            description: "启动 Quickbar AI 工具创建流程。".into(),
            tags: vec!["tool".into(), "create".into()],
            requires_confirmation: true,
            readonly: false,
            input_schema: Some(json!({
                "type": "object",
                "required": ["prompt"],
                "properties": { "prompt": { "type": "string" } }
            })),
            example: None,
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "tool.edit".into(),
            kind: CapabilityKind::Core,
            name: "编辑工具元数据".into(),
            description: "更新用户工具 name/group/icon/description 等元数据。".into(),
            tags: vec!["tool".into(), "edit".into()],
            requires_confirmation: true,
            readonly: false,
            input_schema: None,
            example: None,
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "tool.test".into(),
            kind: CapabilityKind::Core,
            name: "测试工具".into(),
            description: "对工具目录执行 validate/test（不安装）。".into(),
            tags: vec!["tool".into(), "test".into()],
            requires_confirmation: false,
            readonly: true,
            input_schema: None,
            example: None,
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "tool.install".into(),
            kind: CapabilityKind::Core,
            name: "安装工具".into(),
            description: "将已校验工具安装到 home/data 目录。".into(),
            tags: vec!["tool".into(), "install".into()],
            requires_confirmation: true,
            readonly: false,
            input_schema: None,
            example: None,
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "audit.search".into(),
            kind: CapabilityKind::Core,
            name: "审计检索".into(),
            description: "检索动作审计 / 历史记录。".into(),
            tags: vec!["audit".into(), "history".into()],
            requires_confirmation: false,
            readonly: true,
            input_schema: Some(json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer" }
                }
            })),
            example: Some("quickbar capability invoke audit.search --args '{\"query\":\"splash\",\"limit\":10}' --json".into()),
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "history".into(),
            kind: CapabilityKind::Core,
            name: "最近历史".into(),
            description: "列出最近动作历史摘要。".into(),
            tags: vec!["history".into()],
            requires_confirmation: false,
            readonly: true,
            input_schema: Some(json!({
                "type": "object",
                "properties": { "limit": { "type": "integer" } }
            })),
            example: None,
            tool_id: None,
            action_id: None,
        },
        Capability {
            id: "context".into(),
            kind: CapabilityKind::Context,
            name: "运行上下文".into(),
            description: "当前时间/时区、可用模型、最近失败摘要、权限状态。".into(),
            tags: vec!["context".into()],
            requires_confirmation: false,
            readonly: true,
            input_schema: Some(json!({ "type": "object", "properties": {} })),
            example: Some("quickbar capability invoke context --json".into()),
            tool_id: None,
            action_id: None,
        },
    ]
}

fn tool_action_capability(tool: &Tool, action: &crate::core::registry::ToolAction) -> Capability {
    let id = format!("tool:{}:{}", tool.id, action.id);
    let desc = action
        .description
        .clone()
        .or_else(|| tool.description.clone())
        .unwrap_or_else(|| format!("运行 {}.{}", tool.id, action.id));
    Capability {
        id,
        kind: CapabilityKind::ToolAction,
        name: format!("{} · {}", tool.name, action.label),
        description: desc,
        tags: {
            let mut t = vec![tool.id.clone(), action.id.clone()];
            if let Some(g) = &tool.group {
                t.push(g.clone());
            }
            t.extend(tool.keywords.iter().cloned());
            t.extend(tool.aliases.iter().cloned());
            t.extend(action.keywords.iter().cloned());
            t.extend(action.aliases.iter().cloned());
            t
        },
        requires_confirmation: action.confirm,
        readonly: action.readonly,
        input_schema: Some(json!({
            "type": "object",
            "properties": {
                "model": { "type": "string" },
                "args": { "type": "object" }
            }
        })),
        example: Some(format!(
            "quickbar run {} {} --json",
            tool.id, action.id
        )),
        tool_id: Some(tool.id.clone()),
        action_id: Some(action.id.clone()),
    }
}

/// Build the full capability catalog from currently loaded tools.
pub fn build_catalog(tools: &[Tool]) -> Vec<Capability> {
    let mut caps = core_capabilities();
    for tool in tools {
        for action in &tool.actions {
            caps.push(tool_action_capability(tool, action));
        }
    }
    caps
}

fn matches_query(cap: &Capability, query: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    let hay = format!(
        "{} {} {} {}",
        cap.id,
        cap.name,
        cap.description,
        cap.tags.join(" ")
    )
    .to_ascii_lowercase();
    q.split_whitespace().all(|tok| hay.contains(tok))
}

pub fn list_capabilities(tools: &[Tool], query: Option<&str>) -> CapabilityList {
    let all = build_catalog(tools);
    let filtered: Vec<_> = match query {
        Some(q) if !q.trim().is_empty() => all.into_iter().filter(|c| matches_query(c, q)).collect(),
        _ => all,
    };
    let count = filtered.len();
    CapabilityList {
        capabilities: filtered,
        count,
        query: query.map(|s| s.to_string()).filter(|s| !s.trim().is_empty()),
    }
}

pub fn show_capability(tools: &[Tool], id: &str) -> Option<Capability> {
    let needle = id.trim();
    build_catalog(tools)
        .into_iter()
        .find(|c| c.id.eq_ignore_ascii_case(needle))
}

/// Whether a capability id is allowed by an `allowedCapabilities` list.
/// Supports exact ids, `tool:*`, `tool:<id>:*`, and `*` / `all`.
pub fn is_capability_allowed(id: &str, allowed: &[String]) -> bool {
    if allowed.is_empty() {
        return false;
    }
    for entry in allowed {
        let e = entry.trim();
        if e == "*" || e.eq_ignore_ascii_case("all") {
            return true;
        }
        if e == id {
            return true;
        }
        if e.ends_with(":*") {
            let prefix = &e[..e.len() - 1]; // keep trailing ':'
            if id.starts_with(prefix) {
                return true;
            }
        }
        if e.ends_with('*') && !e.ends_with(":*") {
            let prefix = &e[..e.len() - 1];
            if id.starts_with(prefix) {
                return true;
            }
        }
        // bare "tool" / "notify" style aliases
        if e == "tool" && id.starts_with("tool:") {
            return true;
        }
        if e == "notify" && id == "notify" {
            return true;
        }
        if e == "reminder" && (id == "reminder" || id == "calendar") {
            return true;
        }
        if e == "model-status" && (id == "model-status" || id == "model-start") {
            return true;
        }
    }
    false
}

pub fn build_ai_guide(tools: &[Tool]) -> AiGuideReport {
    let caps = build_catalog(tools);
    AiGuideReport {
        version: env!("CARGO_PKG_VERSION").into(),
        summary: "Quickbar AI-native automation: discover capabilities via CLI, then invoke them. Automations store trigger + prompt + agent + allowedCapabilities — no fixed steps array.".into(),
        capability_usage: json!({
            "list": "quickbar capabilities list [--query TEXT] --json",
            "show": "quickbar capabilities show <id> --json",
            "invoke": "quickbar capability invoke <id> [--args JSON] --json",
            "runTool": "quickbar run <tool> <action> [--yes] --json",
        }),
        cli: json!({
            "automation": "quickbar automation list|show|create|update|delete|enable|disable|run|runs|logs --json",
            "chat": "quickbar chat list|show|new|delete|rename --json",
            "aiGuide": "quickbar ai-guide --json"
        }),
        safety: json!({
            "allowedCapabilities": "Automation agent may only invoke ids matching its allowedCapabilities (supports tool:* wildcards).",
            "needsConfirmation": "Dangerous/confirm capabilities return needs_confirmation under unattended runs instead of silent execution.",
            "audit": "Every capability invocation is audited."
        }),
        capabilities_count: caps.len(),
    }
}

/// Compact installed-tools + core-capabilities digest for intent / draft / chat prompts.
/// Prefer calling existing tools (`tool:<id>:<action>`) over inventing new capabilities.
pub fn compact_capabilities_summary(tools: &[Tool], max_chars: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push("## Installed tools (prefer these; use tool:<id>:<action> or tool:<id>:*)".into());
    for tool in tools {
        let mut acts: Vec<String> = tool
            .actions
            .iter()
            .take(10)
            .map(|a| {
                let label = if a.label.trim().is_empty() {
                    a.id.clone()
                } else {
                    a.label.clone()
                };
                format!("{}({})", a.id, truncate_chars(&label, 16))
            })
            .collect();
        if acts.is_empty() {
            acts.push("(no actions)".into());
        }
        let desc = tool
            .description
            .as_deref()
            .map(|d| truncate_chars(d, 48))
            .unwrap_or_default();
        let mut keywords: Vec<&str> = tool.keywords.iter().map(|s| s.as_str()).collect();
        keywords.extend(tool.aliases.iter().map(|s| s.as_str()));
        keywords.truncate(6);
        let kw = if keywords.is_empty() {
            String::new()
        } else {
            format!(" kw={}", keywords.join(","))
        };
        let desc_part = if desc.is_empty() {
            String::new()
        } else {
            format!(" — {desc}")
        };
        lines.push(format!(
            "- {}「{}」: {}{}{}",
            tool.id,
            truncate_chars(&tool.name, 20),
            acts.join(", "),
            desc_part,
            kw
        ));
    }
    if tools.is_empty() {
        lines.push("- (none installed)".into());
    }
    lines.push("## Core capabilities".into());
    lines.push(
        "- notify, reminder, calendar, model-status, model-start, context, history, audit.search, tool.install"
            .into(),
    );
    lines.push(
        "allowedCapabilities examples: tool:us-time-notify:notify-ny, tool:us-time-notify:*, tool:*, notify"
            .into(),
    );
    let mut out = lines.join("\n");
    if out.chars().count() > max_chars {
        out = out.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
    }
    out
}

fn truncate_chars(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        s.to_string()
    } else {
        format!("{}…", chars.into_iter().take(max.saturating_sub(1)).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::{ToolAction, ToolType};

    fn sample_tool() -> Tool {
        Tool {
            id: "splash".into(),
            name: "Splash".into(),
            group: Some("AI".into()),
            icon: None,
            tool_type: ToolType::Builtin,
            plugin: None,
            port: None,
            binary: None,
            models_root: None,
            draft_root: None,
            models: vec![],
            served_aliases: Default::default(),
            actions: vec![ToolAction {
                id: "start".into(),
                label: "启动".into(),
                command: None,
                path: None,
                url: None,
                app: None,
                model: None,
                args: vec![],
                confirm: false,
            readonly: false,
                timeout: None,
                description: None,
                keywords: vec![],
                aliases: vec![],
            }],
            status: None,
            runtime: None,
            entry: None,
            permissions: None,
            timeout: None,
            description: Some("本地 Splash".into()),
            keywords: vec!["llm".into()],
            aliases: vec![],
            source_path: None,
            source: Default::default(),
        }
    }

    #[test]
    fn catalog_includes_core_and_tools() {
        let list = list_capabilities(&[sample_tool()], None);
        assert!(list.count >= 10);
        assert!(list.capabilities.iter().any(|c| c.id == "notify"));
        assert!(list
            .capabilities
            .iter()
            .any(|c| c.id == "tool:splash:start"));
    }

    #[test]
    fn query_filters() {
        let list = list_capabilities(&[sample_tool()], Some("splash 启动"));
        assert!(list.capabilities.iter().any(|c| c.id == "tool:splash:start"));
    }

    #[test]
    fn allowed_wildcards() {
        assert!(is_capability_allowed(
            "tool:splash:start",
            &["tool:*".into()]
        ));
        assert!(is_capability_allowed("notify", &["notify".into()]));
        assert!(!is_capability_allowed(
            "tool.install",
            &["notify".into(), "tool:splash:*".into()]
        ));
        assert!(is_capability_allowed(
            "tool:splash:stop",
            &["tool:splash:*".into()]
        ));
        assert!(is_capability_allowed("anything", &["*".into()]));
    }

    #[test]
    fn compact_summary_includes_tool_actions() {
        let summary = compact_capabilities_summary(&[sample_tool()], 4000);
        assert!(summary.contains("tool:splash") || summary.contains("splash"));
        assert!(summary.contains("start"));
        assert!(summary.contains("notify"));
        assert!(summary.contains("Core capabilities"));
    }

    #[test]
    fn tool_action_readonly_flag_propagates() {
        let mut tool = sample_tool();
        tool.id = "us-time-notify".into();
        tool.name = "美国时间通知".into();
        tool.actions = vec![
            ToolAction {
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
                description: Some("只读查询".into()),
                keywords: vec![],
                aliases: vec![],
            },
            ToolAction {
                id: "notify".into(),
                label: "显示美国时间".into(),
                command: None,
                path: None,
                url: None,
                app: None,
                model: None,
                args: vec![],
                confirm: false,
                readonly: false,
                timeout: None,
                description: None,
                keywords: vec![],
                aliases: vec![],
            },
        ];
        let ny = show_capability(&[tool.clone()], "tool:us-time-notify:notify-ny").unwrap();
        assert!(ny.readonly);
        assert!(!ny.requires_confirmation);
        let notify = show_capability(&[tool], "tool:us-time-notify:notify").unwrap();
        assert!(!notify.readonly);
    }
}
