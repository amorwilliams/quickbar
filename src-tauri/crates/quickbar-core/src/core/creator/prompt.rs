//! Load prompt templates from `prompts/` (repo or app Resources) and assemble
//! a per-draft snapshot file for pi (`--append-system-prompt <file>`).
//!
//! Templates are versioned with the app — no user-editable override directory.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const SNAPSHOT_NAME: &str = "prompt.md";

#[derive(Debug, Clone, Default)]
pub struct PromptHints {
    pub tool_id: Option<String>,
    pub name: Option<String>,
    pub runtime: Option<String>,
    /// Pre-rendered related tools section (empty → omit paragraph body).
    pub related_tools_section: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AssembledPrompt {
    /// Absolute path to the written snapshot (mode 0600 on Unix).
    pub snapshot_path: PathBuf,
    /// Rendered text (also written to the snapshot).
    pub text: String,
}

/// Resolve the prompts directory: env `QUICKBAR_PROMPTS` (tests/dev only) →
/// app bundle `Resources/prompts` → repo `prompts/` next to the crate.
pub fn resolve_prompts_dir() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("QUICKBAR_PROMPTS") {
        let path = PathBuf::from(p.trim());
        if path.is_dir() {
            return Ok(path);
        }
        return Err(format!(
            "QUICKBAR_PROMPTS is set but not a directory: {}",
            path.display()
        ));
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            for rel in ["../Resources/prompts", "prompts", "../prompts"] {
                let c = parent.join(rel);
                if c.is_dir() {
                    return c.canonicalize().or(Ok(c));
                }
            }
        }
    }

    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "../prompts",
        "../../prompts",
        "../../../prompts",
        "prompts",
    ] {
        let c = manifest.join(rel);
        if c.is_dir() {
            return c.canonicalize().or(Ok(c));
        }
    }

    Err(
        "prompts/ directory not found (expected app Resources/prompts or repo prompts/)"
            .into(),
    )
}

pub fn load_template(name: &str) -> Result<String, String> {
    let dir = resolve_prompts_dir()?;
    let path = dir.join(name);
    if !path.is_file() {
        return Err(format!(
            "missing prompt template `{}` under {}",
            name,
            dir.display()
        ));
    }
    fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))
}

fn apply_placeholders(template: &str, pairs: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in pairs {
        let needle = format!("{{{{{key}}}}}");
        out = out.replace(&needle, value);
    }
    out
}

/// Assemble the full system-append prompt and write `draft_dir/prompt.md`.
pub fn write_prompt_snapshot(
    draft_dir: &Path,
    user_request: &str,
    retry_errors: Option<&str>,
    hints: &PromptHints,
) -> Result<AssembledPrompt, String> {
    let system = load_template("creator-system.md")?;
    let guide = load_template("guide-snippet.md")?;
    let schema = load_template("schema-snippet.md")?;

    let errors_section = if let Some(err) = retry_errors.map(str::trim).filter(|s| !s.is_empty()) {
        let retry = load_template("retry-repair.md")?;
        apply_placeholders(&retry, &[("errors", err)])
    } else {
        String::new()
    };

    let staging = draft_dir.display().to_string();
    let runtime = hints
        .runtime
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("(auto / agent choice)");
    let tool_id = hints.tool_id.as_deref().unwrap_or("(none)");
    let name = hints.name.as_deref().unwrap_or("(none)");
    let user_request = user_request.trim();
    let related_tools_section = hints
        .related_tools_section
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("");

    let text = apply_placeholders(
        &system,
        &[
            ("staging", &staging),
            ("guide", &guide),
            ("schema", &schema),
            ("runtime", runtime),
            ("tool_id", tool_id),
            ("name", name),
            ("user_request", user_request),
            ("related_tools_section", related_tools_section),
            ("errors_section", &errors_section),
        ],
    );

    fs::create_dir_all(draft_dir).map_err(|e| format!("create draft dir: {e}"))?;
    let snapshot_path = draft_dir.join(SNAPSHOT_NAME);
    {
        let mut f = fs::File::create(&snapshot_path)
            .map_err(|e| format!("create {}: {e}", snapshot_path.display()))?;
        f.write_all(text.as_bytes())
            .map_err(|e| format!("write {}: {e}", snapshot_path.display()))?;
        f.flush().ok();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&snapshot_path, fs::Permissions::from_mode(0o600));
    }

    Ok(AssembledPrompt {
        snapshot_path,
        text,
    })
}

/// User message passed as the pi print prompt (short; details live in the snapshot).
pub fn build_user_message(user_request: &str, hints: &PromptHints) -> String {
    let mut parts = vec![user_request.trim().to_string()];
    if let Some(id) = &hints.tool_id {
        parts.push(format!("Preferred tool id: {id}"));
    }
    if let Some(name) = &hints.name {
        parts.push(format!("Preferred display name: {name}"));
    }
    if let Some(rt) = &hints.runtime {
        parts.push(format!("Preferred runtime: {rt}"));
    }
    parts.push(
        "Follow the system/append instructions in the prompt snapshot; write only into cwd."
            .into(),
    );
    parts.join("\n\n")
}

pub fn resolve_skill_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("QUICKBAR_TOOL_MAKER_SKILL") {
        let path = PathBuf::from(p.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest.join("../skills/quickbar-tool-maker/SKILL.md"),
        manifest.join("../../skills/quickbar-tool-maker/SKILL.md"),
        manifest.join("../../../skills/quickbar-tool-maker/SKILL.md"),
        manifest.join("skills/quickbar-tool-maker/SKILL.md"),
    ];
    for c in candidates {
        if c.is_file() {
            return c.canonicalize().ok().or(Some(c));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            for rel in [
                "skills/quickbar-tool-maker/SKILL.md",
                "../Resources/skills/quickbar-tool-maker/SKILL.md",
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn loads_repo_templates() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Ensure a polluted env from another test cannot hide the repo prompts/.
        let prev = std::env::var_os("QUICKBAR_PROMPTS");
        std::env::remove_var("QUICKBAR_PROMPTS");
        let dir = resolve_prompts_dir().expect("prompts dir");
        assert!(dir.join("creator-system.md").is_file(), "{}", dir.display());
        let t = load_template("creator-system.md").unwrap();
        assert!(t.contains("{{staging}}"));
        assert!(t.contains("{{user_request}}"));
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_PROMPTS", v),
            None => std::env::remove_var("QUICKBAR_PROMPTS"),
        }
    }

    #[test]
    fn placeholder_replace_and_snapshot() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("QUICKBAR_PROMPTS");
        std::env::remove_var("QUICKBAR_PROMPTS");
        let root = std::env::temp_dir().join(format!("qb-prompt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let hints = PromptHints {
            tool_id: Some("hello".into()),
            name: Some("Hello".into()),
            runtime: Some("bash".into()),
            related_tools_section: Some(
                "- system 系统工具 [actions: clean(清理缓存)] — 清理".into(),
            ),
        };
        let assembled = write_prompt_snapshot(
            &root,
            "make a hello tool",
            Some("entry not found"),
            &hints,
        )
        .expect("assemble");
        assert!(assembled.snapshot_path.is_file());
        assert!(assembled.text.contains(&root.display().to_string()));
        assert!(assembled.text.contains("make a hello tool"));
        assert!(assembled.text.contains("entry not found"));
        assert!(assembled.text.contains("bash"));
        assert!(assembled.text.contains("## Related existing tools"));
        assert!(assembled.text.contains("system"));
        let empty_related = PromptHints {
            related_tools_section: None,
            ..Default::default()
        };
        let empty_snap =
            write_prompt_snapshot(&root.join("empty"), "x", None, &empty_related).unwrap();
        assert!(empty_snap.text.contains("## Related existing tools"));
        // Empty placeholder should not leave a tool id dangling.
        assert!(!empty_snap.text.contains("- system"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&assembled.snapshot_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "snapshot should be 0600, got {mode:o}");
        }
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_PROMPTS", v),
            None => std::env::remove_var("QUICKBAR_PROMPTS"),
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_template_errors() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("qb-prompts-empty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev = std::env::var_os("QUICKBAR_PROMPTS");
        std::env::set_var("QUICKBAR_PROMPTS", &tmp);
        let err = load_template("creator-system.md").unwrap_err();
        assert!(err.contains("missing prompt template"), "{err}");
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_PROMPTS", v),
            None => std::env::remove_var("QUICKBAR_PROMPTS"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}
