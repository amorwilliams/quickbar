//! Narrow the AI capability bridge so agents cannot spawn a free shell.
//!
//! Threat model: an AI agent (automation executor or `capability invoke` with
//! `ai` / `unattended`) may only call ids from the Quickbar capability catalog.
//! It must not smuggle `sh -c` / interpreter invocations in arguments, and it
//! must not run a script-tool entry unless `allowedCapabilities` explicitly
//! allows that capability. User-manual CLI / panel runs skip this bridge.

use crate::core::capabilities::{is_capability_allowed, Capability, CapabilityKind};
use crate::core::registry::{Tool, ToolType};
use serde_json::Value;

const SHELL_IDS: &[&str] = &[
    "shell",
    "bash",
    "sh",
    "zsh",
    "fish",
    "cmd",
    "powershell",
    "pwsh",
    "exec",
    "eval",
];

/// Returns `Some(reason)` when the AI path must deny this invoke.
pub fn deny_reason(
    tools: &[Tool],
    cap: &Capability,
    args: &Value,
    allowed: Option<&[String]>,
) -> Option<String> {
    let id_l = cap.id.to_ascii_lowercase();
    if SHELL_IDS
        .iter()
        .any(|s| id_l == *s || id_l.ends_with(&format!(":{s}")))
    {
        return Some(format!(
            "AI capability bridge denied shell-like capability `{}`",
            cap.id
        ));
    }
    if args_contain_shell(args) {
        return Some(
            "AI capability bridge denied shell invocation in arguments (e.g. sh -c)".into(),
        );
    }
    if is_script_capability(tools, cap) {
        let allowed_ok = allowed
            .map(|list| is_capability_allowed(&cap.id, list))
            .unwrap_or(false);
        if !allowed_ok {
            return Some(format!(
                "AI capability bridge denied script entry `{}` without explicit allowedCapabilities",
                cap.id
            ));
        }
    }
    None
}

fn is_script_capability(tools: &[Tool], cap: &Capability) -> bool {
    if cap.kind != CapabilityKind::ToolAction {
        return false;
    }
    let Some(tool_id) = cap.tool_id.as_deref() else {
        return false;
    };
    tools
        .iter()
        .find(|t| t.id == tool_id)
        .map(|t| t.tool_type == ToolType::Script)
        .unwrap_or(false)
}

fn args_contain_shell(value: &Value) -> bool {
    match value {
        Value::String(s) => looks_like_shell(s),
        Value::Array(items) => items.iter().any(args_contain_shell),
        Value::Object(map) => map.values().any(args_contain_shell),
        _ => false,
    }
}

fn looks_like_shell(raw: &str) -> bool {
    let s = raw.to_ascii_lowercase();
    const NEEDLES: &[&str] = &[
        "sh -c",
        "bash -c",
        "zsh -c",
        "dash -c",
        "/bin/sh",
        "/bin/bash",
        "/bin/zsh",
        "cmd.exe",
        "powershell",
        "pwsh -",
    ];
    NEEDLES.iter().any(|n| s.contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::capabilities::CapabilityKind;
    use crate::core::registry::{ScriptRuntime, ToolAction, ToolSource};
    use serde_json::json;

    fn notify_cap() -> Capability {
        Capability {
            id: "notify".into(),
            kind: CapabilityKind::Core,
            name: "n".into(),
            description: String::new(),
            tags: vec![],
            requires_confirmation: false,
            readonly: false,
            input_schema: None,
            example: None,
            tool_id: None,
            action_id: None,
        }
    }

    fn script_tool() -> Tool {
        Tool {
            id: "hello".into(),
            name: "Hello".into(),
            group: None,
            icon: None,
            tool_type: ToolType::Script,
            plugin: None,
            port: None,
            binary: None,
            models_root: None,
            draft_root: None,
            models: vec![],
            served_aliases: Default::default(),
            actions: vec![ToolAction {
                id: "run".into(),
                label: "Run".into(),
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
            runtime: Some(ScriptRuntime::Bash),
            entry: Some("./run.sh".into()),
            permissions: None,
            timeout: None,
            description: None,
            keywords: vec![],
            aliases: vec![],
            source_path: None,
            source: ToolSource::Home,
        }
    }

    fn script_cap() -> Capability {
        Capability {
            id: "tool:hello:run".into(),
            kind: CapabilityKind::ToolAction,
            name: "run".into(),
            description: String::new(),
            tags: vec![],
            requires_confirmation: false,
            readonly: false,
            input_schema: None,
            example: None,
            tool_id: Some("hello".into()),
            action_id: Some("run".into()),
        }
    }

    #[test]
    fn ai_denies_shell_args_and_unlisted_script() {
        let cap = notify_cap();
        assert!(deny_reason(&[], &cap, &json!({"title": "ok", "body": "x"}), None).is_none());
        assert!(deny_reason(&[], &cap, &json!({"title": "sh -c id", "body": "x"}), None).is_some());
        let tools = [script_tool()];
        let scap = script_cap();
        assert!(deny_reason(&tools, &scap, &json!({}), None).is_some());
        assert!(deny_reason(&tools, &scap, &json!({}), Some(&["notify".into()])).is_some());
        assert!(deny_reason(&tools, &scap, &json!({}), Some(&["tool:hello:run".into()])).is_none());
    }
}
