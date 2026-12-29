//! `DIB-decision-inbox.md`: one list of everything in the Factory that waits
//! for the author, derived from the modules that own each decision. It is
//! never a second source of truth. Each source feeds the list through one
//! inbound adapter (`adapters`); the core (`assemble`) makes the list.

pub mod accept;
pub mod adapters;
pub mod assemble;
pub mod model;
pub mod ops;
pub mod reads;
pub mod reject;

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
pub(crate) mod tests_accept;
#[cfg(test)]
mod tests_adapters;
#[cfg(test)]
mod tests_follow_up_task;
#[cfg(test)]
mod tests_reject;
#[cfg(test)]
mod tests_run_entries;
