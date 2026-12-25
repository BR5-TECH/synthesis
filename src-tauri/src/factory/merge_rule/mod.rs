//! `FMR-factory-merge-rule.md`: the merge of the pull request of a Factory
//! task, by the author or by the rule that the author set. An agent never
//! merges, and no text of an agent, a comment, or a review is an input here.

pub mod finding;
pub mod model;
pub mod ops;

#[cfg(test)]
mod tests;

pub use ops::merge_when_green;
