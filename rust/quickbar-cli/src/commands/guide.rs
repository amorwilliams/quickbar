//! Offline ai-guide command.
use crate::args::Cli;
use crate::client::try_daemon;
use crate::tooldev::{build_ai_guide, print_ai_guide};
use serde_json::json;
use std::process::ExitCode;

pub fn run_ai_guide(cli: &Cli) -> ExitCode {
    // Prefer daemon unified capability guide when available.
    if let Some(client) = try_daemon() {
        if let Ok(v) = client.call("ai_guide", json!({})) {
            if cli.json {
                println!("{}", crate::output::pretty(&v));
            } else {
                println!("{}", crate::output::pretty(&v));
            }
            return ExitCode::SUCCESS;
        }
    }
    let (tools, load_errors) = match try_daemon() {
        Some(client) => {
            let tools = client.call("list_tools", json!({})).ok();
            let errs = client
                .call("load_errors", json!({}))
                .or_else(|_| {
                    client.call("doctor", json!({})).map(|d| {
                        d.get("loadErrors")
                            .or_else(|| d.get("load_errors"))
                            .cloned()
                            .unwrap_or(json!([]))
                    })
                })
                .ok();
            (tools, errs)
        }
        None => (None, None),
    };
    let report = build_ai_guide(tools, load_errors);
    print_ai_guide(&report, cli.json);
    ExitCode::SUCCESS
}

