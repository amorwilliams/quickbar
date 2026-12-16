use crate::args::Cli;
use crate::client::{ApiClient, ApiError};


pub fn handle(cli: &Cli, client: &ApiClient) -> Result<(), ApiError> {
    let info = client.info();
    if cli.json {
        println!("{}", serde_json::to_string_pretty(info).unwrap());
    } else {
        println!("socket  {}", info.socket);
        println!("pid     {}", info.pid);
    }
    Ok(())
}
