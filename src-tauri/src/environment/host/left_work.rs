//! What is only on a host: the work that a delete of the host loses
//! (`CLH-cloud-hosts.md` CLH-FR-CDLH).

use std::path::Path;

use git2::{Repository, StatusOptions};

use crate::changes::canonicalize_lenient;
use crate::environment::laptop::cloud::ProjectWork;
use crate::project_move::{records, Ground};

/// What was not read. The author must not read it as "nothing".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotRead;

impl From<git2::Error> for NotRead {
    fn from(_: git2::Error) -> Self {
        Self
    }
}

/// The drafts, the discussions, and the runs of a project that changed after its
/// last move. A move keeps the digests that this compares (`PMV-project-move.md`
/// PMV-FR-HYBO). With no move, each record is only here.
fn records_after_last_move(repository: &Repository, project: &Path) -> Result<usize, NotRead> {
    let anchor = canonicalize_lenient(repository.commondir().parent().ok_or(NotRead)?);
    let project = canonicalize_lenient(project);
    let offset = project.strip_prefix(&anchor).unwrap_or(Path::new(""));
    let ground = Ground::new(&anchor, offset).map_err(|_| NotRead)?;
    records::changed_after_last_move(&ground).map_err(|_| NotRead)
}

/// The commits of the local branches that no remote has.
fn unpushed(repository: &Repository) -> Result<usize, NotRead> {
    let mut walk = repository.revwalk()?;
    walk.push_glob("refs/heads/*")?;
    // An empty glob is no error: a repository with no remote has each commit
    // here alone.
    walk.hide_glob("refs/remotes/*")?;
    let mut count = 0;
    for commit in walk {
        commit?;
        count += 1;
    }
    Ok(count)
}

fn uncommitted(repository: &Repository) -> Result<usize, NotRead> {
    let mut options = StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    Ok(repository.statuses(Some(&mut options))?.len())
}

/// The folder of the project and each other working copy of its repository.
fn uncommitted_everywhere(repository: &Repository) -> Result<usize, NotRead> {
    let main = Repository::open(repository.commondir())?;
    let mut count = if main.is_bare() { 0 } else { uncommitted(&main)? };
    for name in repository.worktrees()?.iter().filter_map(|name| name.ok().flatten()) {
        // The folder of a working copy can be gone, and then it holds nothing.
        let tree = repository.find_worktree(name)?;
        if tree.validate().is_ok() {
            count += uncommitted(&Repository::open(tree.path())?)?;
        }
    }
    Ok(count)
}

/// `None` where the project has nothing that is only here. A folder with no
/// repository is an error, because all of it is only here.
pub fn of(name: &str, path: &Path) -> Result<Option<ProjectWork>, NotRead> {
    let repository = Repository::discover(path)?;
    let work = ProjectWork {
        name: name.to_string(),
        path: path.to_string_lossy().into_owned(),
        commits: unpushed(&repository)?,
        uncommitted: uncommitted_everywhere(&repository)?,
        records: records_after_last_move(&repository, path)?,
    };
    Ok((work.commits + work.uncommitted + work.records > 0).then_some(work))
}

#[cfg(test)]
mod tests {
    use super::*;

    // CLH-FR-CDLH: the commits of each branch and the files of each working copy.
    #[test]
    fn a_project_names_what_is_only_here() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().canonicalize().unwrap().join("widgets");
        let read = || of("widgets", &path);
        assert_eq!(read(), Err(NotRead), "no folder");
        std::fs::create_dir_all(&path).unwrap();
        assert_eq!(read(), Err(NotRead), "no repository");
        let repository = Repository::init(&path).unwrap();
        let author = git2::Signature::now("A", "a@example.com").unwrap();
        let tree = repository.find_tree(repository.index().unwrap().write_tree().unwrap()).unwrap();
        let commit = |to: &str, parents: &[&git2::Commit]| {
            let made = repository.commit(Some(to), &author, &author, to, &tree, parents).unwrap();
            repository.find_commit(made).unwrap()
        };
        let work = |commits, uncommitted| {
            let path = path.to_string_lossy().into_owned();
            Ok(Some(ProjectWork { name: "widgets".into(), path, commits, uncommitted, records: 0 }))
        };
        let first = commit("HEAD", &[]);
        assert_eq!(read(), work(1, 0), "no remote");
        repository.reference("refs/remotes/origin/main", first.id(), true, "").unwrap();
        assert_eq!(read(), Ok(None), "each commit is on the remote");
        commit("refs/heads/other", &[&first]);
        let side = folder.path().join("side");
        repository.worktree("side", &side, None).unwrap();
        std::fs::write(path.join("a"), "x").unwrap();
        std::fs::write(side.join("b"), "x").unwrap();
        assert_eq!(read(), work(1, 2));
        // A working copy whose folder is gone holds nothing.
        std::fs::remove_dir_all(&side).unwrap();
        assert_eq!(read(), work(1, 1));
        std::fs::write(repository.path().join("HEAD"), "damaged").unwrap();
        assert_eq!(read(), Err(NotRead), "a repository that cannot be read");
    }
}
