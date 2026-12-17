use crate::args::Cli;
use crate::client::{ApiClient, ApiError};
use crate::output::*;
use serde_json::json;


pub fn handle(cli: &Cli, client: &ApiClient, action: &str) -> Result<(), ApiError> {
    let st = match action {
        "status" => client.call("autostart_get", json!({}))?,
        "on" | "enable" => client.call("autostart_set", json!({ "enabled": true }))?,
        "off" | "disable" => client.call("autostart_set", json!({ "enabled": false }))?,
        other => return Err(ApiError::Message(format!("autostart action must be status|on|off, got {other}"))),
    };
    if cli.json {
        println!("{}", pretty(&st));
    } else {
        let on = st.get("enabled").and_then(|e| e.as_bool()).unwrap_or(false);
        let path = st.get("app_path").and_then(|p| p.as_str()).unwrap_or("?");
        println!("autostart {}  app={path}", if on { "on" } else { "off" });
    }
    Ok(())
}

pub fn theme(cli: &Cli, client: &ApiClient, action: &Option<String>) -> Result<(), ApiError> {
    let st = match action.as_deref().unwrap_or("status") {
        "status" | "get" | "show" => client.call("theme_get", json!({}))?,
        "follow" | "follow_system" | "system" | "auto" => client.call("theme_set", json!({ "preference": "follow_system" }))?,
        "light" => client.call("theme_set", json!({ "preference": "light" }))?,
        "dark" => client.call("theme_set", json!({ "preference": "dark" }))?,
        other => return Err(ApiError::Message(format!("theme action must be status|follow|light|dark, got {other}"))),
    };
    if cli.json {
        println!("{}", pretty(&st));
    } else {
        let pref = st.get("preferenceId").or_else(|| st.get("preference_id")).or_else(|| st.get("preference")).and_then(|v| v.as_str()).unwrap_or("?");
        println!("theme {pref}");
    }
    Ok(())
}
