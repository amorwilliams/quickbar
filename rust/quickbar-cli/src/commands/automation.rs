//! AI-native automation CLI.
use crate::args::{AutomationCmd, Cli};
use crate::client::{ApiClient, ApiError};
use crate::output::*;
use serde_json::{json, Value};

pub fn automation(
    cli: &Cli,
    client: &ApiClient,
    action: &AutomationCmd,
) -> Result<(), ApiError> {
    match action {
        AutomationCmd::List => {
            let v = client.call("automation_list", json!({}))?;
            if cli.json {
                println!("{}", pretty(&v));
            } else if let Some(arr) = v.as_array() {
                for a in arr {
                    let id = a.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let name = a.get("name").and_then(|x| x.as_str()).unwrap_or("");
                    let enabled = a.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
                    let next = a
                        .pointer("/trigger/nextRunAt")
                        .or_else(|| a.pointer("/trigger/next_run_at"))
                        .and_then(|x| x.as_u64());
                    let flag = if enabled { "on " } else { "off" };
                    println!("{flag}  {id:<24} {name}  next={next:?}");
                }
            } else {
                println!("{}", pretty(&v));
            }
        }
        AutomationCmd::Show { id } => {
            let v = client.call("automation_show", json!({ "id": id }))?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Create {
            name,
            prompt,
            id,
            cron,
            timezone,
            model,
            enabled,
            overwrite,
        } => {
            let mut params = json!({
                "name": name,
                "prompt": prompt,
                "overwrite": overwrite,
            });
            if let Some(id) = id {
                params["id"] = json!(id);
            }
            if let Some(enabled) = enabled {
                params["enabled"] = json!(enabled);
            }
            if cron.is_some() || timezone.is_some() {
                let mut trigger = json!({ "type": "schedule", "kind": "cron" });
                if let Some(c) = cron {
                    trigger["rrule"] = json!(c);
                }
                if let Some(tz) = timezone {
                    trigger["timezone"] = json!(tz);
                } else {
                    trigger["timezone"] = json!("Asia/Shanghai");
                }
                params["trigger"] = trigger;
            }
            if let Some(model) = model {
                params["agent"] = json!({ "provider": "pi", "model": model });
            }
            let v = client.call("automation_create", params)?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Update { id, patch } => {
            let mut params: Value = serde_json::from_str(patch)
                .map_err(|e| ApiError::Message(format!("--patch JSON: {e}")))?;
            if let Some(obj) = params.as_object_mut() {
                obj.insert("id".into(), json!(id));
            }
            let v = client.call("automation_update", params)?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Delete { id } => {
            let v = client.call("automation_delete", json!({ "id": id }))?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Enable { id } => {
            let v = client.call("automation_enable", json!({ "id": id }))?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Disable { id } => {
            let v = client.call("automation_disable", json!({ "id": id }))?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Run { id, scheduled } => {
            let v = client.call(
                "automation_run",
                json!({ "id": id, "manual": !scheduled }),
            )?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Runs { id, limit } => {
            let mut params = json!({ "limit": limit });
            if let Some(id) = id {
                params["id"] = json!(id);
            }
            let v = client.call("automation_runs", params)?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Logs { id, limit } => {
            let v = client.call(
                "automation_runs",
                json!({ "id": id, "limit": limit }),
            )?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Draft { query } => {
            let v = client.call("automation_draft", json!({ "query": query }))?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Cancel { run_id } => {
            let v = client.call("automation_cancel_run", json!({ "runId": run_id }))?;
            println!("{}", pretty(&v));
        }
        AutomationCmd::Confirm {
            run_id,
            capability_id,
            token,
        } => {
            let v = client.call(
                "automation_confirm_run",
                json!({
                    "runId": run_id,
                    "capabilityId": capability_id,
                    "confirmationToken": token,
                }),
            )?;
            println!("{}", pretty(&v));
        }
    }
    Ok(())
}
