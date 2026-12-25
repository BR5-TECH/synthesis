//! The brief of the Factory (`FBR-factory-brief.md`): the answer to "where are
//! we?", made from data with no AI and no network. [`journal`] keeps the
//! changes of status, [`derive`] is the pure derivation, [`outside`] reads the
//! merges that no task made, and [`ops`] holds the operations.

pub mod derive;
pub mod journal;
pub mod model;
pub mod ops;
pub mod outside;
pub mod text;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ops;
