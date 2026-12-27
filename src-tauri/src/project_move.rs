//! The move of a project from one computer to another one
//! (`PMV-project-move.md`).
//!
//! The same code works on the laptop and in the service of an environment: one
//! side is the source and one is the destination. The laptop runs the move
//! (`runner.rs`) and asks each side for its part (`ops.rs`).
//!
//! The code goes as Git objects and refs. The records of the application go in
//! one archive, in which each path of the source is a neutral name. So both
//! sides can compare their records, also where their folders differ.

mod check;
mod code;
pub mod commands;
mod destination;
mod hold;
mod ids;
mod merge;
pub mod ops;
mod parcel;
mod places;
pub(crate) mod records;
mod runner;
#[cfg(test)]
mod tests;

// Only the service asks for what is only on a host.
#[cfg_attr(not(feature = "windowless"), allow(unused_imports))]
pub(crate) use code::{submodules, uses_lfs};
pub use destination::{find as copy_here, Manifest};
pub(crate) use hold::moves_now;
#[cfg(test)]
pub(crate) use hold::MoveHold;
pub use runner::{copies_here, Moves};

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fs::{FsAccess, FsError};

pub const PROJECT_MOVE_CHANGED: &str = "project-move-changed";

pub const ERR_BLOCKED: &str = "move_blocked";
pub const ERR_DIVERGED: &str = "move_diverged";
pub const ERR_DAMAGED: &str = "move_damaged";
pub const ERR_NO_SPACE: &str = "move_no_space";
pub const ERR_RUNNING: &str = "move_running";
pub const ERR_CANCELLED: &str = "move_cancelled";
/// The project is open on the destination, in another window.
pub const ERR_OPEN_THERE: &str = "move_open_there";
pub const ERR_FAILED: &str = "move_failed";

/// Why a move, or a part of it, did not succeed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveError {
    pub code: String,
    pub message: String,
    /// PMV-FR-CFOI: what changed on both sides.
    #[serde(default, skip_serializing_if = "is_nothing")]
    pub diverged: Box<[Diverged]>,
    /// PMV-FR-MUGP: what stops the move on the destination.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blockers: Vec<Blocker>,
    /// MPU-FR-KVHF: the copy on the destination that stops the move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<Box<str>>,
    /// The kind of the fault for the log, such as `locked`. It holds no path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<Box<str>>,
}

fn is_nothing(diverged: &[Diverged]) -> bool {
    diverged.is_empty()
}

impl MoveError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            diverged: Box::default(),
            blockers: Vec::new(),
            copy: None,
            cause: None,
        }
    }

    /// A code and its cause, as a log record names a failure (PMV-FR-UYNM).
    pub fn logged(&self) -> String {
        match &self.cause {
            // The other side can write any text here.
            Some(cause) if cause.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
                format!("{} ({cause})", self.code)
            }
            _ => self.code.clone(),
        }
    }

    fn with_copy(self, path: &Path) -> Self {
        Self { copy: Some(path.to_string_lossy().into()), ..self }
    }

    fn damaged() -> Self {
        Self::new(
            ERR_DAMAGED,
            "The transfer is not complete on the destination. Nothing of it is used. Try again.",
        )
    }
}

impl From<git2::Error> for MoveError {
    fn from(error: git2::Error) -> Self {
        // The text of libgit2 can hold a path or a URL, so only its code goes on.
        let code = format!("{:?}", error.code()).to_lowercase();
        let message = format!("Git did not do a step of the move ({code}).");
        Self { cause: Some(code.into()), ..Self::new(ERR_FAILED, message) }
    }
}

impl From<FsError> for MoveError {
    fn from(error: FsError) -> Self {
        let kind = error.kind_name();
        let message = format!("A file of the move was not read or written ({kind}).");
        Self { cause: Some(kind.into()), ..Self::new(ERR_FAILED, message) }
    }
}

/// PMV-FR-CFOI: one thing that has new work on both sides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diverged {
    /// `branch`, `draft`, `drafts`, or `record`.
    pub kind: String,
    pub name: String,
    /// The new commits of each side, for a branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<usize>,
}

/// PMV-FR-TUSX, PMV-FR-CQNT: what must end before a move.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocker {
    /// `run`, `run_waits`, `turn`, `factory`, `machine`, `uncommitted`,
    /// `git_operation`, `drafts_conflict`, `drafts_migration`, `not_git`, or
    /// `no_commit`.
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    /// The name of the run or of the stream.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// PMV-FR-AXCP: what stays on the source.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stays {
    /// `ignored`, `stash`, `terminal`, `other_worktree`, `signing`, or `lfs`.
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Goes {
    pub branches: usize,
    pub drafts: usize,
    pub streams: usize,
    pub runs: usize,
}

/// PMV-FR-JCIW.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MoveCheck {
    pub blockers: Vec<Blocker>,
    pub goes: Goes,
    pub stays: Vec<Stays>,
}

/// Where one side keeps a project and its records. It names no open project, so
/// a destination that has the project closed can use it too.
#[derive(Clone)]
pub(crate) struct Ground {
    /// The primary worktree, which is the key of the project.
    pub anchor: PathBuf,
    /// Where the content root is in a worktree.
    pub offset: PathBuf,
    pub short: PathBuf,
    pub data: PathBuf,
    pub fs: std::sync::Arc<FsAccess>,
}

impl Ground {
    pub fn new(anchor: &Path, offset: &Path) -> Result<Self, MoveError> {
        Self::at(anchor, offset, &crate::fs::short_data_dir()?, &crate::fs::app_data_dir()?)
    }

    pub fn at(anchor: &Path, offset: &Path, short: &Path, data: &Path) -> Result<Self, MoveError> {
        let fs = FsAccess::builder()
            .allow_root(anchor)
            .allow_root(short)
            .allow_root(data)
            .owned_root(short)
            .owned_root(data)
            .build()
            .map_err(|_| MoveError::new(ERR_FAILED, "The folder of the project cannot be used."))?;
        Ok(Self {
            anchor: anchor.to_path_buf(),
            offset: offset.to_path_buf(),
            short: short.to_path_buf(),
            data: data.to_path_buf(),
            fs: std::sync::Arc::new(fs),
        })
    }

    /// The key of the project in each store of this computer.
    pub fn key(&self) -> String {
        self.anchor.to_string_lossy().into_owned()
    }

    pub fn places(&self) -> places::Places {
        places::Places::new(&self.anchor, &self.short, &self.data)
    }
}
