//! Remote environments: the service on a host, and the connection of a laptop to
//! it (`../../specifications/core/RNV-remote-environments.md`,
//! `../../specifications/core/RNC-remote-connection.md`).
//!
//! `protocol` is what the two sides say to each other. `service` is the side of
//! the host, and is in the build with no window. `laptop` is the other side.

pub mod address;
pub mod build;
pub mod events;
#[cfg(feature = "desktop")]
pub mod laptop;
pub mod link;
pub mod pairing;
pub mod protocol;
#[cfg(feature = "windowless")]
pub mod service;
pub mod tls;
