//! `AGS-agui-server.md`: a development endpoint of AG-UI 1.0 over HTTP. One
//! request is one run.
//!
//! `listener` takes the requests, `input` reads one, `threads` finds the
//! discussion of its thread, `run` follows the work, and `encode` writes what
//! happened as events of the protocol.

mod encode;
mod input;
mod listener;
mod run;
#[cfg(test)]
pub(crate) mod tests;
mod threads;

pub use listener::start;
