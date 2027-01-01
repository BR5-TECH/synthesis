//! The conflicts of the `synthesis` branch (`CFR-synthesis-conflicts.md`): how two
//! versions of one thing join, and what waits for a person where they do not.
//!
//! The joins are pure: they read three texts and give one text and the pieces with
//! two versions. No join writes a conflict marker, and none stops the sync.

pub mod agent;
pub mod arrive;
pub mod desk;
pub mod disk;
pub mod hld;
pub mod ledger;
pub mod pieces;
pub mod plan;
pub mod saved;
pub mod table;
pub mod task;
pub mod text;
pub mod tree;
