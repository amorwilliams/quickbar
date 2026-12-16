use super::schema::{field_docs_human, tool_json_schema, SCHEMA_VERSION};
use crate::paths::resolve_data_dir;
use crate::scaffold::default_tools_dir;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAvail {
    pub name: String,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsDirsGuide {
    pub builtin: String,
    pub data: String,
    pub home: String,
    pub priority: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiGuideReport {
    pub schema_version: String,
    pub schema: Value,
    pub fields: Value,
    pub script_protocol: Value,
    pub runtimes: Vec<RuntimeAvail>,
    pub dirs: ToolsDirsGuide,
    pub commands: Value,
    pub examples: Vec<String>,
    pub permissions: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_errors: Option<Value>,
}

pub fn build_ai_guide(
    tools: Option<Value>,
    load_errors: Option<Value>,
) -> AiGuideReport {
    let home = default_tools_dir();
    let data = resolve_data_dir().join("tools");
    let builtin = discover_builtin()
        .unwrap_or_else(|| PathBuf::from("(app bundle Resources/tools)"));

    AiGuideReport {
        schema_version: SCHEMA_VERSION.into(),
        schema: tool_json_schema(),
        fields: json!({
            "id": "required; [A-Za-z][A-Za-z0-9_-]{0,63}",
            "name": "required display name",
            "type": "script | command | app | url | builtin",
            "group": "optional panel group",
            "icon": "emoji | https URL | relative image",
            "runtime": "bash | node | deno (script)",
            "entry": "relative script path — never embed script body in YAML",
            "timeout": "seconds (default 30)",
            "permissions": "Deno grants: allow_all, read, write, net, env, run",
            "actions": "[{id,label,args?,confirm?,timeout?}]",
            "status": "{type:script, entry:./status.sh}"
        }),
        script_protocol: json!({
            "runtimes": ["bash", "node", "deno"],
            "cwd": "tool directory (parent of tool.yaml)",
            "env": [
                "QUICKBAR_TOOL_ID",
                "QUICKBAR_TOOL_DIR",
                "QUICKBAR_ACTION_ID",
                "QUICKBAR_TOOL_YAML"
            ],
            "stdout": "plain text or JSON {ok,message}",
            "exit": "0 = ok; non-zero = error"
        }),
        runtimes: detect_runtimes(),
        dirs: ToolsDirsGuide {
            builtin: builtin.display().to_string(),
            data: data.display().to_string(),
            home: home.display().to_string(),
            priority: "builtin < data tools < home ~/.quickbar/tools".into(),
        },
        commands: json!({
            "ai_guide": "quickbar ai-guide [--json]",
            "schema": "quickbar schema [--json]",
            "validate": "quickbar validate <path> [--json]",
            "test": "quickbar test <path> [action] [--all-actions|--action <id>] [--yes] [--json]",
            "install": "quickbar install <path> [--dir home|data|<path>] [--force] [--json]",
            "uninstall": "quickbar uninstall <id> [--force] [--json]",
            "run": "quickbar run <id> <action> [--yes] [--json]",
            "list": "quickbar list [--json]",
            "new": "quickbar new <name> --runtime bash|node|deno"
        }),
        examples: vec![
            repo_example("hello-bash"),
            repo_example("hello-node"),
            repo_example("hello-deno"),
            "tools/examples/custom.example.yaml".into(),
        ],
        permissions: json!({
            "confirm": "actions with confirm:true need panel OK or CLI --yes",
            "dangerous": ["allow_all", "write", "run"],
            "rule": "Ask the user before install/run when dangerous permissions or confirm actions exist"
        }),
        tools,
        load_errors,
    }
}

pub fn print_ai_guide(report: &AiGuideReport, as_json: bool) {
    if as_json {
        println!("{}", serde_json::to_string_pretty(report).unwrap_or_default());
        return;
    }

    println!("Quickbar AI tool guide (schema v{})", report.schema_version);
    println!();
    println!("Tool dirs (priority low→high)");
    println!("  builtin  {}", report.dirs.builtin);
    println!("  data     {}", report.dirs.data);
    println!("  home     {}", report.dirs.home);
    println!("  {}", report.dirs.priority);
    println!();
    println!("Runtimes");
    for r in &report.runtimes {
        if r.available {
            println!(
                "  {:6} ok  {} {}",
                r.name,
                r.path.as_deref().unwrap_or(""),
                r.version.as_deref().unwrap_or("")
            );
        } else {
            println!("  {:6} missing", r.name);
        }
    }
    println!();
    println!("{}", field_docs_human());
    println!();
    println!("Workflow commands");
    if let Some(obj) = report.commands.as_object() {
        for (k, v) in obj {
            println!("  {k:10} {}", v.as_str().unwrap_or(""));
        }
    }
    println!();
    println!("Examples");
    for e in &report.examples {
        println!("  {e}");
    }
    if let Some(errs) = &report.load_errors {
        if let Some(arr) = errs.as_array() {
            if !arr.is_empty() {
                println!();
                println!("Load errors ({})", arr.len());
                for e in arr {
                    let path = e.get("path").and_then(|x| x.as_str()).unwrap_or("?");
                    let msg = e.get("message").and_then(|x| x.as_str()).unwrap_or("?");
                    println!("  {path}: {msg}");
                }
            }
        }
    }
    if let Some(tools) = &report.tools {
        if let Some(arr) = tools.as_array() {
            println!();
            println!("Loaded tools ({})", arr.len());
            for t in arr.iter().take(40) {
                let id = t.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                let source = t.get("source").and_then(|x| x.as_str()).unwrap_or("?");
                let name = t.get("name").and_then(|x| x.as_str()).unwrap_or("");
                println!("  {id:20} [{source}] {name}");
            }
            if arr.len() > 40 {
                println!("  … {} more", arr.len() - 40);
            }
        }
    }
}

fn detect_runtimes() -> Vec<RuntimeAvail> {
    let mut out = Vec::new();
    for (name, ver_args) in [
        ("bash", &["--version"][..]),
        ("node", &["--version"][..]),
        ("deno", &["--version"][..]),
        ("splash", &["--version"][..]),
    ] {
        match which_bin(name) {
            Some(p) => {
                let version = bin_version(&p, ver_args);
                out.push(RuntimeAvail {
                    name: name.into(),
                    available: true,
                    path: Some(p.display().to_string()),
                    version,
                });
            }
            None => out.push(RuntimeAvail {
                name: name.into(),
                available: false,
                path: None,
                version: None,
            }),
        }
    }
    out
}

fn discover_builtin() -> Option<PathBuf> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = manifest.join("../../tools");
    if repo.is_dir() {
        Some(repo.canonicalize().unwrap_or(repo))
    } else {
        None
    }
}

fn repo_example(name: &str) -> String {
    format!("tools/examples/{name}/")
}

fn which_bin(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let p = PathBuf::from(name);
        return p.is_file().then_some(p);
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    if name == "bash" {
        let p = PathBuf::from("/bin/bash");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn bin_version(bin: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(bin).args(args).output().ok()?;
    let text = if !out.stdout.is_empty() {
        String::from_utf8_lossy(&out.stdout)
    } else {
        String::from_utf8_lossy(&out.stderr)
    };
    let line = text.lines().next()?.trim();
    if line.is_empty() {
        None
    } else {
        Some(line.to_string())
    }
}
