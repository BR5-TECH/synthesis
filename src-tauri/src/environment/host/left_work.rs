//! What is only on a host: the work that a delete of the host loses
//! (`CLH-cloud-hosts.md` CLH-FR-CDLH).

use std::path::Path;

use git2::{ErrorCode, Oid, Repository, StatusOptions};

use crate::changes::canonicalize_lenient;
use crate::environment::laptop::cloud::ProjectWork;
use crate::project_move::{records, submodules, uses_lfs, Ground};
use crate::synthesis_store::is_store_worktree_path;

const DRAFTS: &str = ".synthesis/drafts/";

/// What was not read. The author must not read it as "nothing".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotRead;

impl From<git2::Error> for NotRead {
    fn from(_: git2::Error) -> Self {
        Self
    }
}

fn ground_of(repository: &Repository, project: &Path) -> Result<Ground, NotRead> {
    let anchor = canonicalize_lenient(repository.commondir().parent().ok_or(NotRead)?);
    let project = canonicalize_lenient(project);
    let offset = project.strip_prefix(&anchor).unwrap_or(Path::new(""));
    Ground::new(&anchor, offset).map_err(|_| NotRead)
}

/// The commits of the local branches that no remote has, and that went to no other
/// computer with a move (`moved`).
fn unpushed(repository: &Repository, moved: &[String]) -> Result<usize, NotRead> {
    let mut walk = repository.revwalk()?;
    walk.push_glob("refs/heads/*")?;
    // A submodule has its new commits often on no branch.
    match repository.head() {
        Ok(head) => walk.push(head.peel_to_commit()?.id())?,
        // No commit is there yet.
        Err(error) if error.code() == ErrorCode::UnbornBranch => {}
        Err(error) => return Err(error.into()),
    }
    // An empty glob is no error: a repository with no remote has each commit
    // here alone.
    walk.hide_glob("refs/remotes/*")?;
    // A move takes no file of Git LFS along, so these commits are not whole there.
    if !uses_lfs(repository) {
        let known = moved.iter().filter_map(|id| Oid::from_str(id).ok());
        for commit in known.filter_map(|id| repository.find_object(id, None).ok()) {
            if let Ok(commit) = commit.peel_to_commit() {
                walk.hide(commit.id())?;
            }
        }
    }
    let mut count = 0;
    for commit in walk {
        commit?;
        count += 1;
    }
    Ok(count)
}

fn uncommitted_paths(repository: &Repository) -> Result<Vec<String>, NotRead> {
    let mut options = StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    let statuses = repository.statuses(Some(&mut options))?;
    Ok(statuses
        .iter()
        .map(|entry| String::from_utf8_lossy(entry.path_bytes()).into_owned())
        .collect())
}

fn uncommitted(repository: &Repository) -> Result<usize, NotRead> {
    Ok(uncommitted_paths(repository)?.len())
}

/// No move takes these along.
fn stashes(repository: &Repository) -> Result<usize, NotRead> {
    let mut own = Repository::open(repository.commondir())?;
    let mut count = 0;
    own.stash_foreach(|_, _, _| {
        count += 1;
        true
    })?;
    Ok(count)
}

/// The folder of the project and each other working copy of its repository.
fn uncommitted_everywhere(repository: &Repository) -> Result<usize, NotRead> {
    let main = Repository::open(repository.commondir())?;
    let mut count = if main.is_bare() { 0 } else { uncommitted(&main)? };
    for name in repository.worktrees()?.iter().filter_map(|name| name.ok().flatten()) {
        // The folder of a working copy can be gone, and then it holds nothing.
        let tree = repository.find_worktree(name)?;
        if tree.validate().is_err() {
            continue;
        }
        let own = Repository::open(tree.path())?;
        count += match is_store_worktree_path(tree.path()) {
            // The records count the drafts that are not committed.
            true => uncommitted_paths(&own)?.iter().filter(|path| !path.contains(DRAFTS)).count(),
            false => uncommitted(&own)?,
        };
    }
    Ok(count)
}

/// `None` where the project has nothing that is only here. A folder with no
/// repository is an error, because all of it is only here.
pub fn of(name: &str, path: &Path) -> Result<Option<ProjectWork>, NotRead> {
    let repository = Repository::discover(path)?;
    // The drafts, the discussions, and the runs too: a move keeps the digests that this
    // compares (PMV-FR-HYBO). With no move, all of it is only here.
    let ground = ground_of(&repository, path)?;
    let moved = records::commits_elsewhere(&ground);
    let mut commits = unpushed(&repository, &moved)?;
    let main = Repository::open(repository.commondir())?;
    for (_, own) in submodules(&main) {
        commits += unpushed(&own, &moved)?;
    }
    let work = ProjectWork {
        name: name.to_string(),
        path: path.to_string_lossy().into_owned(),
        commits,
        uncommitted: uncommitted_everywhere(&repository)?,
        records: records::changed_after_last_move(&ground).map_err(|_| NotRead)?,
        stashes: stashes(&repository)?,
    };
    let all = work.commits + work.uncommitted + work.records + work.stashes;
    Ok((all > 0).then_some(work))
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
            Ok(Some(ProjectWork {
                name: "widgets".into(),
                path,
                commits,
                uncommitted,
                ..Default::default()
            }))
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
        // No move takes a stash along.
        std::fs::write(path.join("tracked"), "one").unwrap();
        let mut own = Repository::open(&path).unwrap();
        own.stash_save(&author, "s", Some(git2::StashFlags::INCLUDE_UNTRACKED)).unwrap();
        assert_eq!(read().unwrap().unwrap().stashes, 1);
        own.stash_pop(0, None).unwrap();
        std::fs::remove_file(path.join("tracked")).unwrap();
        // A working copy whose folder is gone holds nothing.
        std::fs::remove_dir_all(&side).unwrap();
        assert_eq!(read(), work(1, 1));
        std::fs::write(repository.path().join("HEAD"), "damaged").unwrap();
        assert_eq!(read(), Err(NotRead), "a repository that cannot be read");
    }
}
