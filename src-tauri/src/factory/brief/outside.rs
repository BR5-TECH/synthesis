//! FBR-FR-RGAH, FBR-FR-GZBG: the commits that reached the default branch
//! through no task of the Factory, read from the local repository.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use git2::{Commit, Repository};

use crate::factory::hld::specs::SpecLink;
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

/// The paths that a commit changes against its first parent.
fn changed_paths(repo: &Repository, commit: &Commit<'_>) -> Vec<String> {
    let parent = commit.parent(0).ok().and_then(|p| p.tree().ok());
    let Ok(tree) = commit.tree() else { return Vec::new() };
    let Ok(diff) = repo.diff_tree_to_tree(parent.as_ref(), Some(&tree), None) else {
        return Vec::new();
    };
    diff.deltas()
        .filter_map(|d| d.new_file().path().or_else(|| d.old_file().path()))
        .map(crate::changes::to_forward)
        .collect()
}

/// FBR-FR-RGAH: the commits after `since` that no task record owns, the newest
/// first. `None` where the project has no repository or no default branch.
pub fn outside_merges(
    root: &Path,
    since: &str,
    store: &StateFile,
    specifications: &[SpecLink],
) -> Option<Vec<OutsideMerge>> {
    let branch = crate::git::write_guard::local_default_branch(root)?;
    let repo = crate::changes::open_repo(root).ok()?;
    let own_requests: HashSet<u64> =
        store.tasks.iter().filter_map(|t| t.pull_request.as_ref().map(|p| p.number)).collect();
    let own_commits: HashSet<&str> =
        store.tasks.iter().filter_map(|t| t.merge_commit.as_deref()).collect();
    // A project can stand in a folder of its repository.
    let prefix = repo
        .workdir()
        .and_then(|dir| {
            crate::changes::canonicalize_lenient(root)
                .strip_prefix(crate::changes::canonicalize_lenient(dir))
                .ok()
                .map(crate::changes::to_forward)
        })
        .filter(|p| !p.is_empty())
        .map(|p| format!("{p}/"))
        .unwrap_or_default();
    let features: HashMap<&str, &[String]> =
        specifications.iter().filter_map(|s| Some((s.path.as_str(), s.hld.as_deref()?))).collect();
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
            let mut feature_ids: Vec<String> = Vec::new();
            for path in changed_paths(&repo, &commit) {
                let named = path.strip_prefix(&prefix).and_then(|p| features.get(p));
                for id in named.into_iter().flat_map(|ids| ids.iter()) {
                    if !feature_ids.contains(id) {
                        feature_ids.push(id.clone());
                    }
                }
            }
            feature_ids.sort();
            out.push(OutsideMerge {
                commit: id[..SHORT_ID].to_string(),
                title,
                at: instant,
                pull_request,
                feature_ids,
            });
        }
        at = commit.parent(0).ok();
    }
    Some(out)
}
