//! The task coverage check (`TCV-task-coverage.md`): an agent judges if the
//! change requests of a feature are enough for its ticket, and this module makes
//! the list of requirements, checks the report, computes the status, and marks
//! the result old. A result is advice: nothing else in the Factory reads it.

pub mod model;
mod ops;
mod report;
#[cfg(test)]
mod tests;
pub mod ticket;

pub use ops::{load_impl, old_results, read_input, record_impl, rests_on_any, RecordError};
