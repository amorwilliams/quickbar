use crate::args::Cli;
use crate::client::{ApiClient, ApiError};
use crate::output::*;
use serde_json::json;


use crate::args::ConfigCmd;

pub fn handle(cli: &Cli, client: &ApiClient, action: &ConfigCmd) -> Result<(), ApiError> {
    match action {
        ConfigCmd::Get => {
            let v = client.call("config_get", json!({}))?;
            if cli.json { println!("{}", pretty(&v)); } else { print_config(&v); }
        }
        ConfigCmd::Set { key, value } => {
            let v = client.call("config_set", json!({ "key": key, "value": value }))?;
            if cli.json { println!("{}", pretty(&v)); } else { println!("set {key}"); print_config(&v); }
        }
        ConfigCmd::Unset { key } => {
            let v = client.call("config_unset", json!({ "key": key }))?;
            if cli.json { println!("{}", pretty(&v)); } else { println!("unset {key}"); print_config(&v); }
        }
    }
    Ok(())
}
