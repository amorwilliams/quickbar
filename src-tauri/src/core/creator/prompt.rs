//! System prompt + skill path resolution for tool generation.

use std::path::PathBuf;

/// Condensed authoring rules always appended (works when skill file is missing in bundle).
pub const EMBEDDED_TOOL_MAKER_PROMPT: &str = r#"You are generating a Quickbar script tool for the user.
Write ONLY into the current working directory:
  - tool.yaml (capability declaration; NEVER embed script source in YAML)
  - entry script: run.sh (bash) or run.mjs (node) or run.ts (deno)
Follow Quickbar conventions:
  id: [A-Za-z][A-Za-z0-9_-]{0,63}
  type: script; runtime: bash|node|deno; entry relative path
  actions: at least one {id,label}; use confirm:true for destructive actions
  permissions: only for deno; avoid allow_all/write/run unless necessary
Scripts receive cwd=tool dir and env QUICKBAR_TOOL_ID, QUICKBAR_TOOL_DIR, QUICKBAR_ACTION_ID.
Stdout may be plain text or JSON {"ok":true,"message":"..."}; exit 0 on success.
Do not read or write files outside the cwd. Do not invent network/bash tools.
When finished, ensure tool.yaml + entry exist and are valid."#;

pub fn resolve_skill_path() -> Option<PathBuf> {
    // 1) Env override
    if let Ok(p) = std::env::var("QUICKBAR_TOOL_MAKER_SKILL") {
        let path = PathBuf::from(p.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    // 2) Dev repo: <crate>/../../skills/quickbar-tool-maker/SKILL.md
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest.join("../skills/quickbar-tool-maker/SKILL.md"),
        manifest.join("../../skills/quickbar-tool-maker/SKILL.md"),
        manifest.join("skills/quickbar-tool-maker/SKILL.md"),
    ];
    for c in candidates {
        if c.is_file() {
            return c.canonicalize().ok().or(Some(c));
        }
    }
    // 3) Next to executable / Resources
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            for rel in [
                "skills/quickbar-tool-maker/SKILL.md",
                "../Resources/skills/quickbar-tool-maker/SKILL.md",
                "../Resources/SKILL.md",
            ] {
                let c = parent.join(rel);
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }
    None
}

pub fn build_user_prompt(req_prompt: &str, retry_errors: Option<&str>, hints: &PromptHints) -> String {
    let mut parts = Vec::new();
    parts.push(req_prompt.trim().to_string());
    if let Some(id) = &hints.tool_id {
        parts.push(format!("Preferred tool id: {id}"));
    }
    if let Some(name) = &hints.name {
        parts.push(format!("Preferred display name: {name}"));
    }
    if let Some(rt) = &hints.runtime {
        parts.push(format!("Preferred runtime: {rt}"));
    }
    if let Some(err) = retry_errors {
        parts.push(format!(
            "Previous validation failed. Fix these errors and rewrite files in cwd:\n{err}"
        ));
    }
    parts.join("\n\n")
}

#[derive(Debug, Clone, Default)]
pub struct PromptHints {
    pub tool_id: Option<String>,
    pub name: Option<String>,
    pub runtime: Option<String>,
}
