//! Quick Chat session CLI.
use crate::args::{ChatCmd, Cli};
use crate::client::{ApiClient, ApiError};
use crate::output::*;
use serde_json::json;

pub fn chat(cli: &Cli, client: &ApiClient, action: &ChatCmd) -> Result<(), ApiError> {
    match action {
        ChatCmd::List { query } => {
            let mut params = json!({});
            if let Some(q) = query {
                params["query"] = json!(q);
            }
            let v = client.call("chat_list", params)?;
            if cli.json {
                println!("{}", pretty(&v));
            } else if let Some(arr) = v.as_array() {
                for s in arr {
                    let id = s.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let title = s.get("title").and_then(|x| x.as_str()).unwrap_or("");
                    let n = s
                        .get("messageCount")
                        .or_else(|| s.get("message_count"))
                        .and_then(|x| x.as_u64())
                        .unwrap_or(0);
                    println!("{id:<28} ({n}) {title}");
                }
            } else {
                println!("{}", pretty(&v));
            }
        }
        ChatCmd::Show { id } => {
            let v = client.call("chat_show", json!({ "id": id }))?;
            println!("{}", pretty(&v));
        }
        ChatCmd::New { model, effort } => {
            let mut params = json!({});
            if let Some(m) = model {
                params["model"] = json!(m);
            }
            if let Some(e) = effort {
                params["effort"] = json!(e);
            }
            let v = client.call("chat_new", params)?;
            println!("{}", pretty(&v));
        }
        ChatCmd::Delete { id } => {
            let v = client.call("chat_delete", json!({ "id": id }))?;
            println!("{}", pretty(&v));
        }
        ChatCmd::Rename { id, title } => {
            let v = client.call("chat_rename", json!({ "id": id, "title": title }))?;
            println!("{}", pretty(&v));
        }
        ChatCmd::Clear { id } => {
            let v = client.call("chat_clear", json!({ "id": id }))?;
            println!("{}", pretty(&v));
        }
        ChatCmd::Send { id, message, model } => {
            let mut params = json!({ "id": id, "message": message });
            if let Some(m) = model {
                params["model"] = json!(m);
            }
            let v = client.call("chat_complete", params)?;
            if cli.json {
                println!("{}", pretty(&v));
            } else if let Some(content) = v
                .pointer("/assistant/content")
                .and_then(|c| c.as_str())
            {
                println!("{content}");
            } else {
                println!("{}", pretty(&v));
            }
        }
    }
    Ok(())
}
