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

/// The commits of the branches and the working copies that no remote has, and that no
/// other copy has after a move (`moved`).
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
    for name in repository.worktrees()?.iter().filter_map(|name| name.ok().flatten()) {
        let own = repository.find_worktree(name)?;
        if own.validate().is_ok() {
            walk.push(Repository::open(own.path())?.head()?.peel_to_commit()?.id())?;
        }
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
pub fn of(name: &str, path: &Path, copies: &[String]) -> Result<Option<ProjectWork>, NotRead> {
    let repository = Repository::discover(path)?;
    let ground = ground_of(&repository, path)?;
    let work = ProjectWork { name: name.to_string(), ..read(&ground, &repository, copies)? };
    let all = work.commits + work.uncommitted + work.records + work.stashes;
    let path = path.to_string_lossy().into_owned();
    Ok((all > 0).then_some(ProjectWork { path, ..work }))
}

fn read(
    ground: &Ground,
    repository: &Repository,
    copies: &[String],
) -> Result<ProjectWork, NotRead> {
    // The drafts, the discussions, and the runs too: a move keeps the digests that this
    // compares (PMV-FR-HYBO). With no move, all of it is only here.
    let moved = records::commits_in(ground, copies);
    let mut commits = unpushed(repository, &moved)?;
    let mut stashed = stashes(repository)?;
    let main = Repository::open(repository.commondir())?;
    for (_, own) in submodules(&main) {
        commits += unpushed(&own, &moved)?;
        stashed += stashes(&own)?;
    }
    Ok(ProjectWork {
        commits,
        uncommitted: uncommitted_everywhere(repository)?,
        records: records::changed_after_last_move(ground, copies).map_err(|_| NotRead)?,
        stashes: stashed,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // CLH-FR-CDLH: a commit that a move brought to a copy on the laptop is not only here.
    // Without that copy it is, and so is one of Git LFS, whose files no move takes. The
    // work in a submodule counts too.
    #[test]
    fn only_a_copy_that_is_there_makes_a_commit_safe() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        for name in ["widgets", "part", "short", "data"] {
            std::fs::create_dir_all(root.join(name)).unwrap();
        }
        let author = git2::Signature::now("A", "a@example.com").unwrap();
        let commit = |repository: &Repository| {
            let tree = repository.index().unwrap().write_tree().unwrap();
            let tree = repository.find_tree(tree).unwrap();
            let parent = repository.head().ok().and_then(|head| head.peel_to_commit().ok());
            let parents: Vec<_> = parent.iter().collect();
            repository.commit(Some("HEAD"), &author, &author, "x", &tree, &parents).unwrap()
        };
        let path = root.join("widgets");
        let repository = Repository::init(&path).unwrap();
        let moved = commit(&repository);
        let ground =
            Ground::at(&path, Path::new(""), &root.join("short"), &root.join("data")).unwrap();
        let note = records::Shelves::folder_of(&ground).join("moves.json");
        std::fs::create_dir_all(note.parent().unwrap()).unwrap();
        std::fs::write(&note, format!(r#"{{"l1|/w":{{"commits":["{moved}"]}}}}"#)).unwrap();
        let there = ["l1|/w".to_string()];
        let work = |copies: &[String]| {
            let work = read(&ground, &repository, copies).unwrap();
            (work.commits, work.stashes)
        };
        assert_eq!((work(&there), work(&[])), ((0, 0), (1, 0)));
        commit(&repository);
        assert_eq!((work(&there), work(&[])), ((1, 0), (2, 0)));

        // On the remote, a commit is safe with no copy.
        let head = repository.head().unwrap().target().unwrap();
        repository.reference("refs/remotes/origin/main", head, true, "").unwrap();
        assert_eq!(work(&[]), (0, 0));
        let part = Repository::init(root.join("part")).unwrap();
        commit(&part);
        let url = root.join("part").to_string_lossy().into_owned();
        let mut added = repository.submodule(&url, Path::new("libs"), true).unwrap();
        let mut own = added.clone(None).unwrap();
        added.add_finalize().unwrap();
        own.set_head_detached(own.head().unwrap().target().unwrap()).unwrap();
        assert_eq!(work(&there), (0, 0));
        commit(&own);
        std::fs::write(root.join("widgets/libs/a"), "x").unwrap();
        own.stash_save(&author, "s", Some(git2::StashFlags::INCLUDE_UNTRACKED)).unwrap();
        assert_eq!(work(&there), (1, 1));

        repository.find_reference("refs/remotes/origin/main").unwrap().delete().unwrap();
        assert_eq!(work(&there), (2, 1));
        std::fs::create_dir_all(repository.path().join("lfs")).unwrap();
        assert_eq!(work(&there), (3, 1));
    }

    // CLH-FR-CDLH: the commits of each branch and the files of each working copy.
    #[test]
    fn a_project_names_what_is_only_here() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().canonicalize().unwrap().join("widgets");
        let read = || of("widgets", &path, &[]);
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
