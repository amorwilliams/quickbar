use crate::args::Cli;
use crate::client::{ApiClient, ApiError};
use crate::output::*;
use serde_json::json;


use crate::args::DepsCmd;

pub fn doctor(cli: &Cli, client: &ApiClient) -> Result<(), ApiError> {
    let mut v = client.call("doctor", json!({}))?;
    // Reuse the same snapshot as IPC `health_summary` so `--json` stays equivalent
    // even when talking to an older daemon that only knows `doctor`.
    if v.get("healthSummary").is_none() && v.get("health_summary").is_none() {
        if let Ok(health) = client.call("health_summary", json!({})) {
            if let Some(obj) = v.as_object_mut() {
                obj.insert("healthSummary".into(), health);
            }
        }
    }
    if cli.json { println!("{}", pretty(&v)); } else { print_doctor(&v); }
    Ok(())
}

pub fn handle(cli: &Cli, client: &ApiClient, action: &DepsCmd) -> Result<(), ApiError> {
    match action {
        DepsCmd::Status => {
            let v = client.call("deps_status", json!({}))?;
            if cli.json { println!("{}", pretty(&v)); } else { print_deps(&v); }
        }
        DepsCmd::Install { package } => {
            if package != "splash" {
                return Err(ApiError::Message(format!("unsupported package `{package}` (only splash)")));
            }
            eprintln!("installing splash via brew install incoai/tap/splash…");
            let v = client.call("deps_install", json!({ "package": "splash" }))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
                let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or(if ok { "ok" } else { "failed" });
                if ok { println!("{msg}"); } else { eprintln!("error: {msg}"); }
                if let Some(tail) = v.get("outputTail").and_then(|x| x.as_str()) {
                    if !tail.is_empty() { eprintln!("--- brew output (tail) ---\n{tail}"); }
                }
                if let Some(deps) = v.get("deps") { print_deps(deps); }
                if !ok { return Err(ApiError::Message(msg.to_string())); }
            }
        }
    }
    Ok(())
}
