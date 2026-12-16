use crate::args::Cli;
use crate::client::{ApiClient, ApiError};
use crate::output::*;
use serde_json::json;


use crate::args::PiCmd;

pub fn handle(cli: &Cli, client: &ApiClient, action: &PiCmd) -> Result<(), ApiError> {
    match action {
        PiCmd::Status => {
            let v = client.call("pi_status", json!({}))?;
            if cli.json { println!("{}", pretty(&v)); } else { print_pi_status(&v); }
        }
        PiCmd::Configure => {
            let v = client.call("pi_configure", json!({}))?;
            if cli.json { println!("{}", pretty(&v)); } else { print_pi_configure(&v)?; }
        }
    }
    Ok(())
}
