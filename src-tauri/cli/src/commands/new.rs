//! `quickbar new` scaffold (local; daemon optional reload).
use crate::args::Cli;
use crate::client::try_daemon;
use crate::output::pretty;
use crate::scaffold::{default_tools_dir, print_templates, scaffold, templates_json, RuntimeKind, ScaffoldRequest};
use serde_json::json;
use std::path::PathBuf;

pub fn run_new(
    cli: &Cli,
    name: Option<&str>,
    runtime: Option<&str>,
    dir: Option<&PathBuf>,
    force: bool,
    list_templates: bool,
) -> Result<(), String> {
    if list_templates {
        if cli.json {
            println!("{}", pretty(&templates_json()));
        } else {
            print_templates();
        }
        return Ok(());
    }

    let name = name.ok_or_else(|| {
        "missing <name> (or pass --list-templates). Example: quickbar new my-tool --runtime bash"
            .to_string()
    })?;
    let runtime_s = runtime.ok_or_else(|| {
        "missing --runtime bash|node|deno (or pass --list-templates)".to_string()
    })?;
    let runtime = RuntimeKind::parse(runtime_s)?;
    let parent = dir.cloned().unwrap_or_else(default_tools_dir);

    let result = scaffold(&ScaffoldRequest {
        name: name.to_string(),
        runtime,
        parent_dir: parent,
        force,
    })?;

    let mut reloaded = false;
    let mut reload_error: Option<String> = None;
    if let Some(client) = try_daemon() {
        match client.call("reload", json!({})) {
            Ok(_) => reloaded = true,
            Err(e) => reload_error = Some(e.to_string()),
        }
    }

    if cli.json {
        println!(
            "{}",
            pretty(&json!({
                "ok": true,
                "tool_id": result.tool_id,
                "tool_dir": result.tool_dir,
                "runtime": result.runtime.as_str(),
                "entry": result.entry,
                "yaml": result.yaml_path,
                "script": result.script_path,
                "action": result.action_id,
                "reloaded": reloaded,
                "reload_error": reload_error,
                "run": format!("quickbar run {} {} --yes", result.tool_id, result.action_id),
            }))
        );
    } else {
        println!("created script plugin `{}`", result.tool_id);
        println!("  dir     {}", result.tool_dir.display());
        println!("  runtime {}", result.runtime.as_str());
        println!("  entry   {}", result.entry);
        println!("  edit    {}", result.yaml_path.display());
        println!(
            "  run     quickbar run {} {} --yes",
            result.tool_id, result.action_id
        );
        if reloaded {
            println!("  reload  daemon registry refreshed");
        } else if let Some(err) = reload_error {
            println!("  reload  failed: {err} (restart Quickbar or wait for file watcher)");
        } else {
            println!("  reload  daemon not running (start Quickbar to pick up the tool)");
        }
    }
    Ok(())
}

