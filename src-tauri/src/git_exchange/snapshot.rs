//! The snapshot commit of an execution directory (GBX-FR-MRUE).
//!
//! The tree comes from an in-memory copy of the worktree's index: every file
//! of the working tree is added the way `git add --all` adds it, so the
//! repository's ignore rules apply, and `ignored` leaves out the folders that
//! the run keeps out of its change set. The copy is never written back, so
//! the index on disk does not change.

/// The commit whose tree is the working tree of `repo`. Its first parent is
/// HEAD. `also` is a commit the other machine needs: it is the second parent
/// where HEAD does not reach it. No ref moves.
pub(super) fn snapshot_commit(
    repo: &git2::Repository,
    ignored: &dyn Fn(&str) -> bool,
    also: Option<git2::Oid>,
) -> Result<git2::Oid, git2::Error> {
    let head = repo.head()?.peel_to_commit()?;
    let mut index = repo.index()?;
    // Make the in-memory copy agree with HEAD's tree before the working tree
    // is added, so a path that the run leaves out keeps HEAD's version.
    index.read_tree(&head.tree()?)?;
    let mut leave_out = |path: &std::path::Path, _spec: &[u8]| -> i32 {
        let text = path.to_string_lossy();
        if ignored(&text) {
            1
        } else {
            0
        }
    };
    index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, Some(&mut leave_out))?;
    index.update_all(["*"].iter(), Some(&mut leave_out))?;
    let tree_oid = index.write_tree_to(repo)?;
    let tree = repo.find_tree(tree_oid)?;
    let signature =
        repo.signature().or_else(|_| git2::Signature::now("Synthesis", "synthesis@localhost"))?;
    let unreached = also.filter(|id| {
        *id != head.id() && !repo.graph_descendant_of(head.id(), *id).unwrap_or(false)
    });
    let second = unreached.map(|id| repo.find_commit(id)).transpose()?;
    let parents: Vec<&git2::Commit<'_>> = std::iter::once(&head).chain(second.iter()).collect();
    repo.commit(
        None,
        &signature,
        &signature,
        "Synthesis exchange snapshot of the execution directory",
        &tree,
        &parents,
    )
}
