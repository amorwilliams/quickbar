//! Validate/test/install/uninstall via daemon IPC.
use crate::args::{Cli, Commands};
use crate::client::{ApiClient, ApiError};
use crate::output::{abs_path, pretty, print_install, print_test_result, print_uninstall, print_validate};
use serde_json::json;
use std::process::ExitCode;

pub fn run_tooldev_cmd(cli: &Cli, client: &ApiClient) -> Result<ExitCode, ApiError> {
    match &cli.command {
        Commands::Validate { path } => {
            let abs = abs_path(path)?;
            let report = client.call("tooldev_validate", json!({ "path": abs }))?;
            let ok = report.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            if cli.json {
                println!("{}", pretty(&report));
            } else {
                print_validate(&report);
            }
            Ok(if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        Commands::Test {
            path,
            action,
            action_flag,
            all_actions,
            yes,
        } => {
            let abs = abs_path(path)?;
            let action_id = action_flag.clone().or_else(|| action.clone());
            let results = client.call(
                "tooldev_test",
                json!({
                    "path": abs,
                    "action": action_id,
                    "all_actions": all_actions,
                    "yes": yes,
                }),
            )?;
            let all_ok = results
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .all(|r| r.get("ok").and_then(|v| v.as_bool()).unwrap_or(false))
                })
                .unwrap_or(false);
            if cli.json {
                if let Some(arr) = results.as_array() {
                    if arr.len() == 1 {
                        println!("{}", pretty(&arr[0]));
                    } else {
                        println!("{}", pretty(&results));
                    }
                } else {
                    println!("{}", pretty(&results));
                }
            } else if let Some(arr) = results.as_array() {
                for r in arr {
                    print_test_result(r);
                }
            } else {
                print_test_result(&results);
            }
            Ok(if all_ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        Commands::Install { path, dir, force } => {
            let abs = abs_path(path)?;
            let result = client.call(
                "tooldev_install",
                json!({ "path": abs, "dir": dir, "force": force }),
            )?;
            if cli.json {
                println!("{}", pretty(&result));
            } else {
                print_install(&result);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Uninstall { id, force } => {
            let result =
                client.call("tooldev_uninstall", json!({ "id": id, "force": force }))?;
            if cli.json {
                println!("{}", pretty(&result));
            } else {
                print_uninstall(&result);
            }
            Ok(ExitCode::SUCCESS)
        }
        _ => unreachable!(),
    }
}

