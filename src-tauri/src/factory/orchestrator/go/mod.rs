//! FOR-FR-UBZD to FOR-FR-RJSG: a **Go**. The author lets a whole scope run in
//! one action: it makes the tasks, approves what the author saw, and sets the
//! level `next_gate` for the scope. Only the author's surface calls it
//! (FOR-FR-PSZE): no agent tool reaches it.

pub mod cover;
pub mod model;
pub mod package;
pub mod preview;
pub mod run;

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod tests_package;
