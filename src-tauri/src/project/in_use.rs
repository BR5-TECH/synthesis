//! One program at a time works in a repository: the desktop application, or the
//! service of a remote environment (`RNV-remote-environments.md` RNV-FR-LOCK).
//!
//! Each kind of program has a lock file for each repository. It holds its own
//! one in shared mode, so two windows of one kind do not stop each other, and it
//! opens nothing while the other kind holds its file. The system frees a lock
//! with the end of its process.

use std::path::Path;

use crate::fs::Lock;

pub const ERR_IN_USE: &str = "project_in_use";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Desktop,
    Service,
}

impl Program {
    pub fn this() -> Self {
        if cfg!(not(feature = "desktop")) {
            Self::Service
        } else {
            Self::Desktop
        }
    }

    fn file(self, project: &str) -> String {
        let kind = match self {
            Self::Desktop => "desktop",
            Self::Service => "service",
        };
        let name = &crate::fs::sha256_bytes(project.as_bytes())[..32];
        format!("{name}.{kind}")
    }

    fn other(self) -> Self {
        match self {
            Self::Desktop => Self::Service,
            Self::Service => Self::Desktop,
        }
    }

    /// Why this program cannot open the project that the other one holds.
    fn refused(self) -> String {
        let computer = crate::environment::computer_name();
        match self {
            Self::Desktop => format!(
                "{ERR_IN_USE}: The environment service on {computer} works in this project. Open it as a project of that environment, or stop its work there."
            ),
            Self::Service => format!(
                "{ERR_IN_USE}: The Synthesis application on {computer} has this project open. Close it there first."
            ),
        }
    }
}

/// Take the project for this program, for the life of the returned lock.
pub fn take(folder: &Path, program: Program, project: &str) -> Result<Option<Lock>, String> {
    // A folder that cannot hold a lock is no reason to open nothing.
    let Ok(own) = Lock::shared(&folder.join(program.file(project))) else { return Ok(None) };
    // Only the other program takes this lock for itself alone.
    if own.is_none() {
        return Err(program.refused());
    }
    if Lock::is_held(&folder.join(program.other().file(project))) {
        return Err(program.refused());
    }
    Ok(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNV-FR-LOCK: a repository has one kind of program, and the end of the
    // holder frees it. Another repository is free.
    #[test]
    fn two_kinds_of_program_do_not_share_a_repository() {
        let folder = tempfile::tempdir().unwrap();
        let take = |program, project| take(folder.path(), program, project);
        let service = take(Program::Service, "/a").unwrap();
        assert!(service.is_some());
        let refused = take(Program::Desktop, "/a").unwrap_err();
        assert!(refused.starts_with("project_in_use: "), "{refused}");
        assert!(take(Program::Desktop, "/b").is_ok());
        drop(service);
        let first = take(Program::Desktop, "/a").unwrap();
        let second = take(Program::Desktop, "/a").unwrap();
        assert!(first.is_some() && second.is_some(), "one kind does not stop itself");
        assert!(take(Program::Service, "/a").is_err());
        drop((first, second));
        assert!(take(Program::Service, "/a").is_ok());
    }
}
