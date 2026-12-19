//! Capability catalog CLI (`capabilities` / `capability`).
use crate::args::{CapabilitiesCmd, CapabilityCmd, Cli};
use crate::client::{ApiClient, ApiError};
use crate::output::*;
use serde_json::{json, Value};

pub fn capabilities(
    cli: &Cli,
    client: &ApiClient,
    action: &CapabilitiesCmd,
) -> Result<(), ApiError> {
    match action {
        CapabilitiesCmd::List { query } => {
            let mut params = json!({});
            if let Some(q) = query {
                params["query"] = json!(q);
            }
            let v = client.call("capabilities_list", params)?;
            if cli.json {
                println!("{}", pretty(&v));
            } else if let Some(caps) = v.get("capabilities").and_then(|c| c.as_array()) {
                for c in caps {
                    let id = c.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let name = c.get("name").and_then(|x| x.as_str()).unwrap_or("");
                    let kind = c.get("kind").and_then(|x| x.as_str()).unwrap_or("");
                    println!("{id:<28} [{kind}] {name}");
                }
                println!("({} capabilities)", caps.len());
            } else {
                println!("{}", pretty(&v));
            }
        }
        CapabilitiesCmd::Show { id } => {
            let v = client.call("capabilities_show", json!({ "id": id }))?;
            println!("{}", pretty(&v));
        }
    }
    Ok(())
}

pub fn capability(
    cli: &Cli,
    client: &ApiClient,
    action: &CapabilityCmd,
) -> Result<(), ApiError> {
    match action {
        CapabilityCmd::Invoke {
            id,
            args,
            yes,
            unattended,
            ai,
            token,
        } => {
            let args_v: Value = match args {
                Some(s) => serde_json::from_str(s)
                    .map_err(|e| ApiError::Message(format!("--args JSON: {e}")))?,
                None => json!({}),
            };
            let mut params = json!({
                "id": id,
                "args": args_v,
                "confirmed": yes,
                "unattended": *unattended || *ai,
                "ai": *ai,
            });
            if let Some(t) = token {
                params["confirmationToken"] = json!(t);
            }
            let v = client.call("capability_invoke", params)?;
            if cli.json {
                println!("{}", pretty(&v));
            } else {
                let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
                if ok {
                    println!("ok  {id}");
                    if let Some(r) = v.get("result") {
                        println!("{}", pretty(r));
                    }
                } else {
                    let err = v
                        .get("error")
                        .and_then(|x| x.as_str())
                        .unwrap_or("failed");
                    emit_err(cli, err);
                    return Err(ApiError::Message(err.into()));
                }
            }
        }
    }
    Ok(())
}
