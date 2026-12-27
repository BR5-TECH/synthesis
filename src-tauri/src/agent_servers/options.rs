//! The start options of the servers (APS-FR-AFDS, APS-FR-DSDP, APS-FR-HDHT,
//! AGS-FR-AQXY).

use std::net::SocketAddr;

use crate::agent_memory::StoreChoice;

const ACP: &str = "--acp-server";
const AGUI: &str = "--agui-server";
const MEMORY: &str = "--acp-memory";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub acp: Option<SocketAddr>,
    pub agui: Option<SocketAddr>,
    pub memory: StoreChoice,
}

/// The options of `args`, or `None` where each server stays off. An error is the
/// sentence that ends the start.
pub fn parse(args: &[String]) -> Result<Option<Options>, String> {
    let value = |name: &str| -> Result<Option<&String>, String> {
        let Some(at) = args.iter().position(|a| a == name) else { return Ok(None) };
        args.get(at + 1).map(Some).ok_or_else(|| format!("The option {name} needs a value."))
    };
    let address = |name: &str| -> Result<Option<SocketAddr>, String> {
        let Some(address) = value(name)? else { return Ok(None) };
        let address: SocketAddr = address
            .parse()
            .map_err(|_| format!("{name} needs an IP address and a port, such as 127.0.0.1:0."))?;
        if !address.ip().is_loopback() {
            return Err(format!("{name} takes a loopback address only, such as 127.0.0.1:0."));
        }
        Ok(Some(address))
    };
    let memory = value(MEMORY)?;
    let (acp, agui) = (address(ACP)?, address(AGUI)?);
    if acp.is_none() && agui.is_none() {
        return match memory {
            Some(_) => Err(format!("The option {MEMORY} needs the option {ACP} or {AGUI}.")),
            None => Ok(None),
        };
    }
    let memory = match memory.map(String::as_str) {
        None | Some("sqlite") => StoreChoice::Sqlite,
        Some("in_memory") => StoreChoice::InMemory,
        Some("off") => StoreChoice::Off,
        Some(_) => return Err(format!("{MEMORY} is sqlite, in_memory, or off.")),
    };
    Ok(Some(Options { acp, agui, memory }))
}
