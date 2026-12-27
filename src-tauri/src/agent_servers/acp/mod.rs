//! `APS-acp-server.md`: a server of the Agent Client Protocol. `listener` takes
//! the connections, `connection` speaks JSON-RPC, and `encode` writes the
//! session events for one version of the protocol.

mod connection;
mod encode;
mod listener;
#[cfg(test)]
pub(crate) mod tests;

pub use listener::start;
