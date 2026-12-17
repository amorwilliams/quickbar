//! `quickbar new` — thin IPC client for daemon scaffold.
use crate::args::Cli;
use crate::client::{ApiClient, ApiError};
use crate::output::pretty;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::ExitCode;

pub fn run_new(
    cli: &Cli,
    client: &ApiClient,
    name: Option<&str>,
    runtime: Option<&str>,
    dir: Option<&PathBuf>,
    force: bool,
    list_templates: bool,
) -> Result<ExitCode, ApiError> {
    if list_templates {
        let templates = client.call("tooldev_templates", json!({}))?;
        if cli.json {
            println!("{}", pretty(&templates));
        } else {
            print_templates_human(&templates);
        }
        return Ok(ExitCode::SUCCESS);
    }

    let name = name.ok_or_else(|| {
        ApiError::Message(
            "missing <name> (or pass --list-templates). Example: quickbar new my-tool --runtime bash"
                .into(),
        )
    })?;
    let runtime = runtime.ok_or_else(|| {
        ApiError::Message("missing --runtime bash|node|deno (or pass --list-templates)".into())
    })?;
    let dir = dir.map(|p| {
        if p.is_absolute() {
            p.display().to_string()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(p).display().to_string())
                .unwrap_or_else(|_| p.display().to_string())
        }
    });

    let result = client.call(
        "tooldev_scaffold",
        json!({
            "name": name,
            "runtime": runtime,
            "dir": dir,
            "force": force,
        }),
    )?;

    if cli.json {
        println!("{}", pretty(&result));
    } else {
        print_scaffold_human(&result);
    }
    Ok(ExitCode::SUCCESS)
}

fn print_templates_human(templates: &Value) {
    println!("Script plugin templates (runtime → entry):");
    if let Some(arr) = templates.as_array() {
        for t in arr {
            let runtime = t.get("runtime").and_then(|v| v.as_str()).unwrap_or("?");
            let entry = t.get("entry").and_then(|v| v.as_str()).unwrap_or("?");
            let notes = t.get("notes").and_then(|v| v.as_str()).unwrap_or("");
            println!("  {runtime:5} → {entry:8}  {notes}");
        }
    }
    println!();
    println!("Examples:");
    println!("  quickbar new my-tool --runtime bash");
    println!("  quickbar new my-node --runtime node");
    println!("  quickbar new my-deno --runtime deno");
    println!("  quickbar new my-tool --runtime bash --force   # overwrite existing dir");
}

fn print_scaffold_human(result: &Value) {
    let tool_id = result.get("tool_id").and_then(|v| v.as_str()).unwrap_or("?");
    let tool_dir = result.get("tool_dir").and_then(|v| v.as_str()).unwrap_or("?");
    let runtime = result.get("runtime").and_then(|v| v.as_str()).unwrap_or("?");
    let entry = result.get("entry").and_then(|v| v.as_str()).unwrap_or("?");
    let yaml = result.get("yaml").and_then(|v| v.as_str()).unwrap_or("?");
    let run = result.get("run").and_then(|v| v.as_str()).unwrap_or("");
    println!("created script plugin `{tool_id}`");
    println!("  dir     {tool_dir}");
    println!("  runtime {runtime}");
    println!("  entry   {entry}");
    println!("  edit    {yaml}");
    if !run.is_empty() {
        println!("  run     {run}");
    }
    let reloaded = result
        .get("reloaded")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if reloaded {
        println!("  reload  daemon registry refreshed");
    } else if let Some(err) = result.get("reload_error").and_then(|v| v.as_str()) {
        println!("  reload  failed: {err} (restart Quickbar or wait for file watcher)");
    } else {
        println!("  reload  daemon not running (start Quickbar to pick up the tool)");
    }
}
