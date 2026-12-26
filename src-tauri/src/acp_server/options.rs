//! The start options of the server (APS-FR-AFDS, APS-FR-DSDP, APS-FR-HDHT).

use std::net::SocketAddr;

use crate::agent_memory::StoreChoice;

const SERVER: &str = "--acp-server";
const MEMORY: &str = "--acp-memory";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub address: SocketAddr,
    pub memory: StoreChoice,
}

/// The options of `args`, or `None` where the server stays off. An error is the
/// sentence that ends the start.
pub fn parse(args: &[String]) -> Result<Option<Options>, String> {
    let value = |name: &str| -> Result<Option<&String>, String> {
        let Some(at) = args.iter().position(|a| a == name) else { return Ok(None) };
        args.get(at + 1).map(Some).ok_or_else(|| format!("The option {name} needs a value."))
    };
    let memory = value(MEMORY)?;
    let Some(address) = value(SERVER)? else {
        return match memory {
            Some(_) => Err(format!("The option {MEMORY} needs the option {SERVER}.")),
            None => Ok(None),
        };
    };
    let address: SocketAddr = address
        .parse()
        .map_err(|_| format!("{SERVER} needs an IP address and a port, such as 127.0.0.1:0."))?;
    if !address.ip().is_loopback() {
        return Err(format!("{SERVER} takes a loopback address only, such as 127.0.0.1:0."));
    }
    let memory = match memory.map(String::as_str) {
        None | Some("sqlite") => StoreChoice::Sqlite,
        Some("in_memory") => StoreChoice::InMemory,
        Some("off") => StoreChoice::Off,
        Some(_) => return Err(format!("{MEMORY} is sqlite, in_memory, or off.")),
    };
    Ok(Some(Options { address, memory }))
}
