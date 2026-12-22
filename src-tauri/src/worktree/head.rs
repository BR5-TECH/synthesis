//! The `HEAD` of a worktree, read for its row in the worktree list.

use std::path::Path;

use git2::Repository;

/// Resolve a present worktree's `HEAD` into `(branch, short hash, detached)`.
pub(crate) fn head_of(path: &Path) -> (Option<String>, String, bool) {
    let Ok(repo) = Repository::open(path) else {
        return (None, String::new(), false);
    };
    let Ok(head) = repo.head() else {
        // An unborn `HEAD` — a repository with no commit yet — has no
        // resolvable reference, but the symbolic target still names the branch
        // the first commit will create, so the row can label itself with it
        // rather than falling back to the directory's basename.
        let branch = repo.find_reference("HEAD").ok().and_then(|r| {
            r.symbolic_target()
                .ok()
                .flatten()
                .and_then(|t| t.strip_prefix("refs/heads/"))
                .map(|b| b.to_string())
        });
        return (branch, String::new(), false);
    };
    let short = head
        .peel_to_commit()
        .ok()
        .map(|c| {
            let id = c.id().to_string();
            id.chars().take(7).collect::<String>()
        })
        .unwrap_or_default();
    if repo.head_detached().unwrap_or(false) {
        (None, short, true)
    } else {
        (head.shorthand().ok().map(|s| s.to_string()), short, false)
    }
}
