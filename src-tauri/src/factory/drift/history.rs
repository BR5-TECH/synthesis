//! DRF-FR-KUOZ: the proof of a newer decision, from the Git history of the
//! checkout alone.
//!
//! A quote has a **last change**: the commit from which on the file holds it
//! without a break up to the pinned commit. A decision is the last change of a
//! quote of a specification or of the code, where that commit is newer than the
//! last change of each quoted HLD text. An HLD text that is not committed yet is
//! newer than every commit, so nothing proves a decision against it.

use git2::{Oid, Repository};

use super::model::{HldEdit, Level, Side};
use super::sources::{blob_text, Sources};
use super::text::{apply_edit, Normalized};

/// How many commits one walk reads at most. A longer history proves nothing.
const MAX_WALK: usize = 200_000;
/// How many changed files of one commit are read to follow a moved text.
const MAX_MOVED_FROM: usize = 500;
/// A shorter quote can stand in many files, so it is not followed to another
/// file.
const MIN_MOVED_QUOTE: usize = 24;

fn holds(repo: &Repository, commit: Oid, path: &str, quote: &str) -> Option<Oid> {
    let tree = repo.find_commit(commit).ok()?.tree().ok()?;
    let (blob, text) = blob_text(repo, &tree, path)?;
    Normalized::of(&text).holds(quote).then_some(blob)
}

fn blob_at(repo: &Repository, commit: Oid, path: &str) -> Option<Oid> {
    let tree = repo.find_commit(commit).ok()?.tree().ok()?;
    Some(tree.get_path(std::path::Path::new(path)).ok()?.id())
}

/// The file that lost `quote` in `commit`, where the text moved: a text that
/// moves to another file is no new decision.
fn moved_from(repo: &Repository, commit: Oid, path: &str, quote: &str) -> Option<(Oid, String)> {
    if quote.trim().chars().count() < MIN_MOVED_QUOTE {
        return None;
    }
    let commit = repo.find_commit(commit).ok()?;
    let parent = commit.parent(0).ok()?;
    let diff =
        repo.diff_tree_to_tree(parent.tree().ok().as_ref(), commit.tree().ok().as_ref(), None);
    let diff = diff.ok()?;
    diff.deltas()
        .filter(|d| matches!(d.status(), git2::Delta::Deleted | git2::Delta::Modified))
        .take(MAX_MOVED_FROM)
        .filter_map(|d| d.old_file().path().map(|p| p.to_string_lossy().into_owned()))
        .find(|old| {
            old != path
                && holds(repo, parent.id(), old, quote).is_some()
                && holds(repo, commit.id(), old, quote).is_none()
        })
        .map(|old| (parent.id(), old))
}

/// The last change of `quote` in the file at `path`, seen from `head`, or `None`
/// where the file of that commit does not hold it.
pub(super) fn last_change(repo: &Repository, head: Oid, path: &str, quote: &str) -> Option<Oid> {
    let (mut at, mut path) = (head, path.to_string());
    let mut blob = holds(repo, at, &path, quote)?;
    for _ in 0..MAX_WALK {
        let parents: Vec<Oid> = repo.find_commit(at).ok()?.parent_ids().collect();
        // A parent with the same file holds the quote too, and is not read.
        let older = parents
            .iter()
            .find(|p| blob_at(repo, **p, &path) == Some(blob))
            .map(|p| (*p, blob))
            .or_else(|| {
                parents.iter().find_map(|p| holds(repo, *p, &path, quote).map(|found| (*p, found)))
            });
        if let Some((parent, found)) = older {
            (at, blob) = (parent, found);
            continue;
        }
        match moved_from(repo, at, &path, quote) {
            Some((parent, old)) => {
                blob = holds(repo, parent, &old, quote)?;
                (at, path) = (parent, old);
            }
            None => return Some(at),
        }
    }
    None
}

/// Whether commit `a` is newer than commit `b`: a descendant of it, or, where
/// neither one descends from the other, the one with the later time.
fn is_newer(repo: &Repository, a: Oid, b: Oid) -> bool {
    if a == b || repo.graph_descendant_of(b, a).unwrap_or(false) {
        return false;
    }
    if repo.graph_descendant_of(a, b).unwrap_or(false) {
        return true;
    }
    let time = |oid| repo.find_commit(oid).map(|c| c.time().seconds()).unwrap_or_default();
    time(a) > time(b)
}

/// DRF-FR-KUOZ: the commit that proves a newer decision for the sides of a
/// difference, or `None`. `named` is the commit that the agent named. It counts
/// where it is one of the proofs, and the application takes another proof
/// otherwise.
pub fn proof_of(sources: &Sources, sides: &[Side], named: Option<&str>) -> Option<Oid> {
    let repo = &sources.repo;
    let change = |side: &Side| {
        let (path, quote) = side.quoted()?;
        last_change(repo, sources.commit, &sources.agent_path(path), quote)
    };
    let hld: Vec<&Side> =
        sides.iter().filter(|s| s.level == Level::Hld && s.quote.is_some()).collect();
    if hld.is_empty() {
        return None;
    }
    // One HLD quote that is in no commit is newer than every commit.
    let texts: Vec<Oid> = hld.into_iter().map(change).collect::<Option<_>>()?;
    let mut proofs: Vec<Oid> = Vec::new();
    // A specification states a decision, so it comes before the code.
    for level in [Level::Specification, Level::Code] {
        for commit in sides.iter().filter(|s| s.level == level).filter_map(change) {
            if texts.iter().all(|text| is_newer(repo, commit, *text)) && !proofs.contains(&commit) {
                proofs.push(commit);
            }
        }
    }
    let is_named = |oid: &&Oid| {
        named.map(str::trim).is_some_and(|id| {
            id.len() >= 7 && oid.to_string().starts_with(&id.to_ascii_lowercase())
        })
    };
    proofs.iter().find(is_named).or(proofs.first()).copied()
}

/// DRF-FR-KUOZ: whether `edits` change a quoted HLD text: the file with them no longer
/// holds the quote.
pub fn changes_quoted_hld(sources: &Sources, sides: &[Side], edits: &[HldEdit]) -> bool {
    let after = |path: &str| {
        let of_file = edits.iter().filter(|edit| edit.path == path);
        of_file.fold(sources.text(path).unwrap_or_default(), |text, edit| {
            apply_edit(&text, edit).unwrap_or(text)
        })
    };
    let hld = sides.iter().filter(|side| side.level == Level::Hld);
    hld.filter_map(Side::quoted).any(|(path, quote)| !Normalized::of(&after(path)).holds(quote))
}

/// The subject and the instant of a commit.
pub fn commit_facts(sources: &Sources, commit: Oid) -> Option<(String, String)> {
    let commit = sources.repo.find_commit(commit).ok()?;
    let subject = commit.summary().ok().flatten().unwrap_or_default().trim().to_string();
    Some((subject, crate::notes::format_rfc3339_utc(commit.time().seconds())))
}
