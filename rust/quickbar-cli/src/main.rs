//! Thin Quickbar CLI — talks to the tray daemon over a Unix domain socket.
mod args;
mod client;
mod commands;
mod output;
mod paths;
mod tooldev;

use args::{Cli, Commands, LogsCmd};
use clap::Parser;
use client::ensure_daemon;
use commands::guide::run_ai_guide;
use commands::logs::list_splash_logs;
use commands::new::run_new;
use commands::tooldev::run_tooldev_cmd;
use commands::run_cmd;
use output::{emit_err, pretty};
use serde_json::json;
use std::process::ExitCode;
use tooldev::tool_json_schema;

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Some(dir) = &cli.data_dir {
        std::env::set_var("QUICKBAR_DATA", dir);
    }

    // Prefs path does not need the daemon.
    if matches!(cli.command, Commands::Prefs) {
        let dir = paths::resolve_data_dir();
        let prefs = dir.join("preferences.json");
        if cli.json {
            println!("{}", json!({ "data_dir": dir, "prefs": prefs }));
        } else {
            println!("data_dir  {}", dir.display());
            println!("prefs     {}", prefs.display());
        }
        return ExitCode::SUCCESS;
    }

    // Splash logs live under /tmp; no daemon required.
    if let Commands::Logs { action } = &cli.command {
        match action {
            LogsCmd::Splash { open } => {
                let logs = list_splash_logs();
                if cli.json {
                    println!("{}", json!({ "logs": logs }));
                } else if logs.is_empty() {
                    println!("(no /tmp/splash-*.log yet — start a Splash model first)");
                } else {
                    for p in &logs {
                        println!("{p}");
                    }
                }
                if *open {
                    let Some(last) = logs.last() else {
                        emit_err(&cli, "no splash log to open");
                        return ExitCode::from(1);
                    };
                    if let Err(e) = std::process::Command::new("open").arg(last).status() {
                        emit_err(&cli, &format!("open {last}: {e}"));
                        return ExitCode::from(1);
                    }
                }
                return ExitCode::SUCCESS;
            }
        }
    }

    // Schema / ai-guide stay offline (static guide). Mutating tooldev needs daemon.
    match &cli.command {
        Commands::Schema => {
            let schema = tool_json_schema();
            println!("{}", pretty(&schema));
            return ExitCode::SUCCESS;
        }
        Commands::AiGuide => {
            return run_ai_guide(&cli);
        }
        _ => {}
    }

    let client = match ensure_daemon(!cli.no_spawn) {
        Ok(c) => c,
        Err(e) => {
            emit_err(&cli, &e.to_string());
            return ExitCode::from(1);
        }
    };

    // Tooldev mutate/check via daemon IPC (thin client; logic lives in core).
    match &cli.command {
        Commands::New {
            name,
            runtime,
            dir,
            force,
            list_templates,
        } => {
            return match run_new(
                &cli,
                &client,
                name.as_deref(),
                runtime.as_deref(),
                dir.as_ref(),
                *force,
                *list_templates,
            ) {
                Ok(code) => code,
                Err(e) => {
                    emit_err(&cli, &e.to_string());
                    ExitCode::from(1)
                }
            };
        }
        Commands::Validate { .. }
        | Commands::Test { .. }
        | Commands::Install { .. }
        | Commands::Uninstall { .. } => {
            return match run_tooldev_cmd(&cli, &client) {
                Ok(code) => code,
                Err(e) => {
                    emit_err(&cli, &e.to_string());
                    ExitCode::from(1)
                }
            };
        }
        _ => {}
    }

    match run_cmd(&cli, &client) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            emit_err(&cli, &e.to_string());
            ExitCode::from(3)
        }
    }
}

