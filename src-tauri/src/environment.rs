//! Remote environments: the service on a host, and the connection of a laptop to
//! it (`../../specifications/core/RNV-remote-environments.md`,
//! `../../specifications/core/RNC-remote-connection.md`).
//!
//! `protocol` is what the two sides say to each other. `service` is the side of
//! the host, and only the build with no window serves it. `laptop` is the other
//! side.

pub mod address;
pub mod build;
pub mod copy;
pub mod events;
#[cfg(any(feature = "windowless", test))]
// The tests of the application use a part of it.
#[cfg_attr(not(feature = "windowless"), allow(dead_code))]
pub mod host;
pub mod kept;
pub mod laptop;
pub mod link;
pub mod pairing;
pub mod protocol;
pub mod repository;
#[cfg(feature = "windowless")]
pub mod service;
pub mod tls;

/// The name of this computer, as the other side shows it.
pub(crate) fn computer_name() -> String {
    #[cfg(unix)]
    {
        let mut name = [0u8; 256];
        // SAFETY: the buffer is as long as the call is told, and it stays valid.
        let failed = unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len() - 1) } != 0;
        let end = name.iter().position(|byte| *byte == 0).unwrap_or(0);
        if failed {
            String::new()
        } else {
            String::from_utf8_lossy(&name[..end]).into_owned()
        }
    }
    #[cfg(not(unix))]
    std::env::var("COMPUTERNAME").unwrap_or_default()
}
