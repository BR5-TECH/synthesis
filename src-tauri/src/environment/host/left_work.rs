//! What is only on a host: the work that a delete of the host loses
//! (`CLH-cloud-hosts.md` CLH-FR-CDLH).

use std::path::Path;

use git2::{Repository, StatusOptions};

use crate::changes::canonicalize_lenient;
use crate::environment::laptop::cloud::ProjectWork;
use crate::project_move::{records, Ground};

/// The drafts, the discussions, and the runs of a project that changed after its
/// last move. A move keeps the digests that this compares (`PMV-project-move.md`
/// PMV-FR-HYBO). With no move, each record is only here.
fn records_after_last_move(repository: &Repository, project: &Path) -> usize {
    let count = || {
        let anchor = canonicalize_lenient(repository.commondir().parent()?);
        let project = canonicalize_lenient(project);
        let offset = project.strip_prefix(&anchor).unwrap_or(Path::new(""));
        let ground = Ground::new(&anchor, offset).ok()?;
        records::changed_after_last_move(&ground).ok()
    };
    count().unwrap_or_default()
}

/// The commits of the local branches that no remote has.
fn unpushed(repository: &Repository) -> usize {
    let count = || {
        let mut walk = repository.revwalk()?;
        walk.push_glob("refs/heads/*")?;
        // An empty glob is no error: a repository with no remote has each commit
        // here alone.
        walk.hide_glob("refs/remotes/*")?;
        Ok::<usize, git2::Error>(walk.count())
    };
    count().unwrap_or_default()
}

fn uncommitted(repository: &Repository) -> usize {
    let mut options = StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    repository.statuses(Some(&mut options)).map(|found| found.len()).unwrap_or_default()
}

/// The folder of the project and each other working copy of its repository.
fn uncommitted_everywhere(repository: &Repository) -> usize {
    let names = repository.worktrees().ok();
    let linked = names.iter().flat_map(|names| names.iter()).filter_map(|name| {
        let tree = repository.find_worktree(name.ok().flatten()?).ok()?;
        Repository::open(tree.path()).ok()
    });
    let main = Repository::open(repository.commondir()).ok();
    let main = main.filter(|main| !main.is_bare());
    main.iter().map(uncommitted).chain(linked.map(|tree| uncommitted(&tree))).sum()
}

/// `None` where the project has nothing that is only here.
pub fn of(name: &str, path: &Path) -> Option<ProjectWork> {
    let repository = Repository::discover(path).ok();
    let work = ProjectWork {
        name: name.to_string(),
        commits: repository.as_ref().map(unpushed).unwrap_or_default(),
        uncommitted: repository.as_ref().map(uncommitted_everywhere).unwrap_or_default(),
        records: repository
            .as_ref()
            .map(|repository| records_after_last_move(repository, path))
            .unwrap_or_default(),
    };
    (work.commits + work.uncommitted + work.records > 0).then_some(work)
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
        assert_eq!(read(), None, "no folder");
        let repository = Repository::init(&path).unwrap();
        let author = git2::Signature::now("A", "a@example.com").unwrap();
        let tree = repository.find_tree(repository.index().unwrap().write_tree().unwrap()).unwrap();
        let commit = |to: &str, parents: &[&git2::Commit]| {
            let made = repository.commit(Some(to), &author, &author, to, &tree, parents).unwrap();
            repository.find_commit(made).unwrap()
        };
        let work = |commits, uncommitted| {
            Some(ProjectWork { name: "widgets".into(), commits, uncommitted, records: 0 })
        };
        let first = commit("HEAD", &[]);
        assert_eq!(read(), work(1, 0), "no remote");
        repository.reference("refs/remotes/origin/main", first.id(), true, "").unwrap();
        assert_eq!(read(), None, "each commit is on the remote");
        commit("refs/heads/other", &[&first]);
        let side = folder.path().join("side");
        repository.worktree("side", &side, None).unwrap();
        std::fs::write(path.join("a"), "x").unwrap();
        std::fs::write(side.join("b"), "x").unwrap();
        assert_eq!(read(), work(1, 2));
    }
}
