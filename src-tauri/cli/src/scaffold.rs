//! Scaffold a new script plugin under the user (or custom) tools directory.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeKind {
    Bash,
    Node,
    Deno,
}

impl RuntimeKind {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bash" | "sh" => Ok(Self::Bash),
            "node" | "js" | "mjs" => Ok(Self::Node),
            "deno" | "ts" => Ok(Self::Deno),
            other => Err(format!(
                "unknown runtime `{other}` (use bash | node | deno)"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Node => "node",
            Self::Deno => "deno",
        }
    }

    pub fn entry_name(self) -> &'static str {
        match self {
            Self::Bash => "run.sh",
            Self::Node => "run.mjs",
            Self::Deno => "run.ts",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScaffoldRequest {
    pub name: String,
    pub runtime: RuntimeKind,
    pub parent_dir: PathBuf,
    pub force: bool,
}

#[derive(Debug, Clone)]
pub struct ScaffoldResult {
    pub tool_id: String,
    pub tool_dir: PathBuf,
    pub runtime: RuntimeKind,
    pub entry: String,
    pub yaml_path: PathBuf,
    pub script_path: PathBuf,
    pub action_id: String,
}

/// Validate tool folder / id name: `[a-zA-Z][a-zA-Z0-9_-]*`, length 1..=64.
pub fn validate_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("name must not be empty".into());
    }
    if name.len() > 64 {
        return Err("name must be at most 64 characters".into());
    }
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("name must not contain path separators or `..`".into());
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err("name must not be empty".into());
    };
    if !first.is_ascii_alphabetic() {
        return Err("name must start with a letter (a-z / A-Z)".into());
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(
            "name may only contain letters, digits, `_`, and `-`".into(),
        );
    }
    Ok(())
}

pub fn default_tools_dir() -> PathBuf {
    if let Ok(p) = std::env::var("QUICKBAR_USER_TOOLS") {
        let path = PathBuf::from(p.trim());
        if !path.as_os_str().is_empty() {
            return expand_tilde(&path);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".quickbar").join("tools");
    }
    PathBuf::from(".quickbar").join("tools")
}

fn expand_tilde(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if s == "~" {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home);
        }
    }
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    path.to_path_buf()
}

pub fn templates_json() -> Value {
    json!([
        {
            "runtime": "bash",
            "entry": "run.sh",
            "actions": ["run", "json"],
            "notes": "Executable shell script; exit 0 = ok."
        },
        {
            "runtime": "node",
            "entry": "run.mjs",
            "actions": ["run", "json"],
            "notes": "Requires node on PATH (nvm/Homebrew ok via daemon resolve)."
        },
        {
            "runtime": "deno",
            "entry": "run.ts",
            "actions": ["run", "json"],
            "notes": "Requires deno; permissions mapped to --allow-* flags."
        }
    ])
}

pub fn print_templates() {
    println!("Script plugin templates (runtime → entry):");
    println!("  bash   → run.sh   actions: run, json");
    println!("  node   → run.mjs  actions: run, json  (needs node)");
    println!("  deno   → run.ts   actions: run, json  (needs deno; permissions in YAML)");
    println!();
    println!("Examples:");
    println!("  quickbar new my-tool --runtime bash");
    println!("  quickbar new my-node --runtime node");
    println!("  quickbar new my-deno --runtime deno --dir ~/Library/Application\\ Support/com.quickbar.app/tools");
    println!("  quickbar new my-tool --runtime bash --force   # overwrite existing dir");
}

pub fn scaffold(req: &ScaffoldRequest) -> Result<ScaffoldResult, String> {
    validate_name(&req.name)?;
    let parent = expand_tilde(&req.parent_dir);
    if parent
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        // Allow absolute paths; reject explicit `..` segments after expand.
        return Err(format!(
            "parent dir must not contain `..`: {}",
            parent.display()
        ));
    }

    let tool_dir = parent.join(&req.name);
    // Validated names have no separators; join cannot escape parent.
    if tool_dir
        .strip_prefix(&parent)
        .ok()
        .and_then(|rel| rel.to_str())
        != Some(req.name.as_str())
    {
        return Err("refusing to create tool outside parent directory".into());
    }

    if tool_dir.exists() {
        if !req.force {
            return Err(format!(
                "already exists: {} (pass --force to overwrite)",
                tool_dir.display()
            ));
        }
        fs::remove_dir_all(&tool_dir).map_err(|e| {
            format!("failed to remove {}: {e}", tool_dir.display())
        })?;
    }

    fs::create_dir_all(&tool_dir)
        .map_err(|e| format!("create {}: {e}", tool_dir.display()))?;

    let entry = req.runtime.entry_name();
    let yaml_path = tool_dir.join("tool.yaml");
    let script_path = tool_dir.join(entry);

    fs::write(&yaml_path, tool_yaml(&req.name, req.runtime, entry))
        .map_err(|e| format!("write {}: {e}", yaml_path.display()))?;
    fs::write(&script_path, script_body(req.runtime))
        .map_err(|e| format!("write {}: {e}", script_path.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if req.runtime == RuntimeKind::Bash {
            let mut perms = fs::metadata(&script_path)
                .map_err(|e| e.to_string())?
                .permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&script_path, perms)
                .map_err(|e| format!("chmod +x {}: {e}", script_path.display()))?;
        }
    }

    Ok(ScaffoldResult {
        tool_id: req.name.clone(),
        tool_dir,
        runtime: req.runtime,
        entry: entry.to_string(),
        yaml_path,
        script_path,
        action_id: "run".into(),
    })
}

fn tool_yaml(name: &str, runtime: RuntimeKind, entry: &str) -> String {
    let title = title_case(name);
    match runtime {
        RuntimeKind::Bash => format!(
            r#"# Script plugin scaffold — edit freely; Quickbar hot-reloads this folder.
# Docs: docs/ARCHITECTURE.md (Plugin vs ScriptRuntime)
id: {name}
name: {title}
icon: 🐚
type: script
runtime: bash
entry: ./{entry}
timeout: 15
actions:
  - id: run
    label: 打招呼
  - id: json
    label: JSON 结果
    args: ["--json"]
"#
        ),
        RuntimeKind::Node => format!(
            r#"# Script plugin scaffold — requires node on PATH (daemon resolves nvm/Homebrew).
id: {name}
name: {title}
icon: 🟩
type: script
runtime: node
entry: ./{entry}
timeout: 15
actions:
  - id: run
    label: 打招呼
  - id: json
    label: JSON 结果
    args: ["--json"]
"#
        ),
        RuntimeKind::Deno => format!(
            r#"# Script plugin scaffold — requires deno; permissions → Deno --allow-* flags.
id: {name}
name: {title}
icon: 🦕
type: script
runtime: deno
entry: ./{entry}
timeout: 15
permissions:
  allow_all: false
  read: ["."]
  env: [""]   # bare --allow-env (QUICKBAR_* vars)
  # net / write / run omitted → not granted
actions:
  - id: run
    label: 打招呼
  - id: json
    label: JSON 结果
    args: ["--json"]
"#
        ),
    }
}

fn script_body(runtime: RuntimeKind) -> String {
    match runtime {
        RuntimeKind::Bash => r#"#!/usr/bin/env bash
set -euo pipefail
# Env from Quickbar ScriptRuntime: QUICKBAR_TOOL_ID, QUICKBAR_ACTION_ID, QUICKBAR_TOOL_DIR
tool="${QUICKBAR_TOOL_ID:-?}"
action="${QUICKBAR_ACTION_ID:-?}"
now="$(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo unknown)"
case "${1:-}" in
  --json)
    printf '{"ok":true,"message":"hello from bash · %s/%s · %s"}\n' "$tool" "$action" "$now"
    ;;
  *)
    echo "hello from bash · tool=$tool action=$action · $now"
    ;;
esac
"#
        .into(),
        RuntimeKind::Node => r#"#!/usr/bin/env node
const args = process.argv.slice(2);
const tool = process.env.QUICKBAR_TOOL_ID || "?";
const action = process.env.QUICKBAR_ACTION_ID || "?";
const now = new Date().toISOString();
if (args.includes("--json")) {
  console.log(JSON.stringify({ ok: true, message: `hello from node · ${tool}/${action} · ${now}` }));
  process.exit(0);
}
console.log(`hello from node · tool=${tool} action=${action} · ${now}`);
"#
        .into(),
        RuntimeKind::Deno => r#"const args = Deno.args;
const tool = Deno.env.get("QUICKBAR_TOOL_ID") ?? "?";
const action = Deno.env.get("QUICKBAR_ACTION_ID") ?? "?";
const now = new Date().toISOString();
if (args.includes("--json")) {
  console.log(JSON.stringify({ ok: true, message: `hello from deno · ${tool}/${action} · ${now}` }));
  Deno.exit(0);
}
console.log(`hello from deno · tool=${tool} action=${action} · ${now}`);
"#
        .into(),
    }
}

fn title_case(name: &str) -> String {
    name.split(|c| c == '-' || c == '_')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let mut c = s.chars();
            match c.next() {
                None => String::new(),
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn rejects_bad_names() {
        assert!(validate_name("").is_err());
        assert!(validate_name("../x").is_err());
        assert!(validate_name("a/b").is_err());
        assert!(validate_name("1abc").is_err());
        assert!(validate_name("has space").is_err());
        assert!(validate_name("ok-tool_1").is_ok());
    }

    #[test]
    fn scaffolds_bash_under_tmp() {
        let root = std::env::temp_dir().join(format!(
            "qb-scaffold-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let res = scaffold(&ScaffoldRequest {
            name: "demo-bash".into(),
            runtime: RuntimeKind::Bash,
            parent_dir: root.clone(),
            force: false,
        })
        .unwrap();
        assert!(res.yaml_path.is_file());
        assert!(res.script_path.is_file());
        let yaml = fs::read_to_string(&res.yaml_path).unwrap();
        assert!(yaml.contains("runtime: bash"));
        assert!(yaml.contains("id: demo-bash"));
        // second without force fails
        assert!(scaffold(&ScaffoldRequest {
            name: "demo-bash".into(),
            runtime: RuntimeKind::Bash,
            parent_dir: root.clone(),
            force: false,
        })
        .is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
