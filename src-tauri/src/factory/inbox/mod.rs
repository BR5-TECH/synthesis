//! `DIB-decision-inbox.md`: one list of everything in the Factory that waits
//! for the author, derived from the modules that own each decision. It is
//! never a second source of truth.

pub mod model;
pub mod ops;

#[cfg(test)]
mod tests;
