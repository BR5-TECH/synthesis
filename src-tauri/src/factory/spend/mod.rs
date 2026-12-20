//! `SPL-spend-and-limits.md`: the record of what the Factory spends, and the
//! cost gate at the limit that the author set. Tokens are recorded always,
//! and money only where the vendor reports it. Nothing is estimated and
//! nothing is forecast.

pub mod ledger;
pub mod model;
pub mod ops;
pub mod turn;
pub mod usage;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_gate;
