//! FBR-FR-RGAH, FBR-FR-GZBG: the commits that reached the default branch
//! through no task of the Factory, read from the local repository.

use std::collections::HashSet;
use std::path::Path;

use git2::{Commit, Repository};

use crate::factory::orchestrator::store::StateFile;

use super::model::OutsideMerge;

/// FBR-FR-RGAH: how many commits one read looks at.
const MAX_COMMITS: usize = 200;
/// The length of a short commit id.
const SHORT_ID: usize = 7;

/// FBR-FR-GZBG: the pull request number of a merge title: `Title (#12)`, or
/// `Merge pull request #12 from …`.
pub fn pull_request_of(title: &str) -> Option<u64> {
    let title = title.trim();
    if let Some(rest) = title.strip_prefix("Merge pull request #") {
        return rest.split_whitespace().next()?.parse().ok();
    }
    title.strip_suffix(')')?.rsplit_once("(#")?.1.parse().ok()
}

/// The tip of the newest local copy of the default branch: the branch itself,
/// or the remote-tracking one.
fn newest_tip<'r>(repo: &'r Repository, branch: &str) -> Option<Commit<'r>> {
    let mut names = vec![format!("refs/heads/{branch}")];
    if let Some(remote) = crate::changes::primary_remote_name(repo) {
        names.push(format!("refs/remotes/{remote}/{branch}"));
    }
    names
        .iter()
        .filter_map(|name| repo.find_reference(name).ok()?.peel_to_commit().ok())
        .max_by_key(|commit| commit.time().seconds())
}

/// FBR-FR-RGAH: the commits after `since` that no task record owns, the newest
/// first. `None` where the project has no repository or no default branch.
pub fn outside_merges(root: &Path, since: &str, store: &StateFile) -> Option<Vec<OutsideMerge>> {
    let branch = crate::git::write_guard::local_default_branch(root)?;
    let repo = crate::changes::open_repo(root).ok()?;
    let own_requests: HashSet<u64> =
        store.tasks.iter().filter_map(|t| t.pull_request.as_ref().map(|p| p.number)).collect();
    let own_commits: HashSet<&str> =
        store.tasks.iter().filter_map(|t| t.merge_commit.as_deref()).collect();
    let mut out = Vec::new();
    let mut at = newest_tip(&repo, &branch);
    for _ in 0..MAX_COMMITS {
        let Some(commit) = at else { break };
        let instant = crate::notes::format_rfc3339_utc(commit.time().seconds());
        if instant.as_str() <= since {
            break;
        }
        let title = commit.summary().ok().flatten().unwrap_or_default().to_string();
        let id = commit.id().to_string();
        let pull_request = pull_request_of(&title);
        let own = own_commits.contains(id.as_str())
            || pull_request.is_some_and(|n| own_requests.contains(&n));
        if !own {
            out.push(OutsideMerge {
                commit: id[..SHORT_ID].to_string(),
                title,
                at: instant,
                pull_request,
            });
        }
        at = commit.parent(0).ok();
    }
    Some(out)
}
