//! The check trees of a run: on which Git tree each check of its record ran
//! (`../ai/GRL-graduation-loop.md` GRL-FR-ICGH, GRL-FR-KYYW, GRL-FR-DWRG,
//! GRL-FR-XWOU, GRL-FR-ZTQI).
//!
//! A check that ran on one tree has the same result on the same tree, so a
//! later turn does not run it again. The application says what changed since
//! each check ran. Which check a changed path needs is the project's rule,
//! which the agent applies and the review verifies.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::*;
use crate::graduation::{
    CarriedCheck, ChangedSinceCheck, CheckNames, CheckTrees, EarlierChecks, ReportedChecks,
};

/// GRL-FR-DWRG: the most paths one entry names.
const BOUND: usize = 200;

/// The working copy as it stands, ready to compare with the check trees.
struct WorkingTree {
    repo: git2::Repository,
    tree: git2::Oid,
}

impl WorkingTree {
    /// Read without the check folder, as the change set of the run is.
    fn read(worktree: &Path, run: &GraduationRun) -> Result<Self, String> {
        let base = run.base_commit.as_deref().ok_or("the run has no base commit")?;
        let derived = crate::graduation::commit::run_tree(worktree, base)?;
        let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
        let tree = match derived {
            Some(derived) => derived.tree,
            // The working copy holds nothing the base does not.
            None => {
                let base = git2::Oid::from_str(base).map_err(|e| e.to_string())?;
                repo.find_commit(base).map_err(|e| e.to_string())?.tree_id()
            }
        };
        Ok(WorkingTree { repo, tree })
    }

    /// The paths that differ from `check_tree`, or an error where that tree
    /// cannot be read any more.
    fn changed_since(&self, check_tree: &str) -> Result<BTreeSet<String>, String> {
        let then = git2::Oid::from_str(check_tree).map_err(|e| e.to_string())?;
        let paths = crate::graduation::commit::paths_between(&self.repo, then, self.tree)?;
        Ok(paths.into_iter().collect())
    }
}

fn bounded(paths: BTreeSet<String>) -> ChangedSinceCheck {
    ChangedSinceCheck {
        changed_paths_omitted: paths.len().saturating_sub(BOUND) as u32,
        changed_paths: paths.into_iter().take(BOUND).collect(),
    }
}

/// GRL-FR-DWRG: one entry for each check tree, the unnamed one last.
fn earlier_checks(
    worktree: &Path,
    run: &GraduationRun,
    trees: &CheckTrees,
) -> Result<Vec<EarlierChecks>, String> {
    let now = WorkingTree::read(worktree, run)?;
    let mut by_tree: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (name, tree) in &trees.named {
        by_tree.entry(tree).or_default().push(name.clone());
    }
    by_tree
        .into_iter()
        .chain(trees.unnamed.as_deref().map(|tree| (tree, Vec::new())))
        .map(|(tree, checks)| {
            Ok(EarlierChecks { checks, changed: bounded(now.changed_since(tree)?) })
        })
        .collect()
}

/// GRL-FR-KYYW, GRL-FR-DWRG: what a turn that keeps the check folder is told.
/// An empty answer is a folder with nothing to use.
///
/// `owns_folder` is a turn that keeps the folder for this record alone. Where
/// there is nothing to use, the check trees then go with the folder.
/// `starts_episode` is a turn whose answer must not leave the report as it
/// stands now (GRL-FR-XWOU).
pub(super) fn for_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    owns_folder: bool,
    starts_episode: bool,
) -> Vec<EarlierChecks> {
    let report = checks_folder::report_digest(worktree);
    let trees = run.checkpoint.check_trees.clone().filter(|_| report.is_some());
    let entries = match &trees {
        Some(trees) => earlier_checks(worktree, run, trees).unwrap_or_else(|reason| {
            logging::log_warn(
                app,
                &crate::logging::BUFFER,
                &[Domain::Ai, Domain::Backend],
                "graduation could not compare the check record with the working copy",
                log_fields! { "run_id" => run.id.clone(), "reason" => reason },
            );
            Vec::new()
        }),
        None => Vec::new(),
    };
    let removed = owns_folder && entries.is_empty();
    if removed {
        run.checkpoint.check_trees = None;
    }
    if starts_episode {
        run.checkpoint.kept_report = report.filter(|_| !removed);
    }
    if !entries.is_empty() {
        logging::log_info(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation kept the check record of an earlier turn",
            log_fields! {
                "run_id" => run.id.clone(),
                "trees" => entries.len() as i64,
                "unchanged" => entries
                    .iter()
                    .filter(|entry| entry.changed == Default::default())
                    .count() as i64,
            },
        );
    }
    entries
}

/// The tree that a completed answer sets its check trees to.
pub(super) enum AnswerTree {
    /// The working copy as it stands, because the turn just ended.
    Now,
    /// GRD-FR-VTQS: the tree kept with the answer, or `None` where none was.
    Kept(Option<String>),
}

/// GRD-FR-HWKB: the tree of the working copy as a turn left it.
pub(super) fn left_by_turn(worktree: &Path, run: &GraduationRun) -> Result<String, String> {
    WorkingTree::read(worktree, run).map(|now| now.tree.to_string())
}

/// GRL-FR-ICGH: the check trees after a completed answer. `names` is what the
/// answer says of its checks, or `None` for a recorded escalation. The caller
/// saves the run.
pub(super) fn after_answer<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    names: Option<&CheckNames>,
    tree: &AnswerTree,
) {
    let ran = names.map(|names| names.ran.as_slice()).unwrap_or_default();
    let held = run.checkpoint.check_trees.is_some();
    if ran.is_empty() && (held || names.is_some()) {
        return;
    }
    let read = match tree {
        AnswerTree::Now => left_by_turn(worktree, run),
        AnswerTree::Kept(Some(tree)) => Ok(tree.clone()),
        // The failed read was logged when the answer was kept.
        AnswerTree::Kept(None) => return,
    };
    let tree = match read {
        Ok(tree) => tree,
        Err(reason) => {
            logging::log_warn(
                app,
                &crate::logging::BUFFER,
                &[Domain::Ai, Domain::Backend],
                "graduation could not read the tree of a check record",
                log_fields! { "run_id" => run.id.clone(), "reason" => reason },
            );
            // The trees that stand are older than this answer, so what they
            // say changed is never too little.
            return;
        }
    };
    let trees = run.checkpoint.check_trees.get_or_insert_default();
    if names.is_none() {
        trees.unnamed = Some(tree);
        return;
    }
    for name in ran {
        trees.named.insert(name.clone(), tree.clone());
    }
}

/// GRL-FR-XWOU: whether an accepted answer says that a check ran while the
/// report is still the one of an earlier turn. It ends the episode.
pub(super) fn left_report_unwritten(
    worktree: &Path,
    run: &mut GraduationRun,
    names: &CheckNames,
) -> bool {
    let kept = run.checkpoint.kept_report.take();
    kept.is_some() && !names.ran.is_empty() && checks_folder::report_digest(worktree) == kept
}

/// GRL-FR-ZTQI: what the review is told about the checks of the accepted
/// answer, read against the working copy as it stands at the dispatch.
///
/// A comparison that fails reads as a list that leaves paths out, so the review
/// does not take the check as one that ran on this change.
pub(super) fn reported(worktree: &Path, run: &GraduationRun) -> Option<ReportedChecks> {
    let names = run.checkpoint.reported_checks.as_ref()?;
    let trees = run.checkpoint.check_trees.clone().unwrap_or_default();
    let now = if names.carried.is_empty() { None } else { WorkingTree::read(worktree, run).ok() };
    let unknown = || ChangedSinceCheck { changed_paths: Vec::new(), changed_paths_omitted: 1 };
    let changed = |name: &str| -> Option<ChangedSinceCheck> {
        let now = now.as_ref()?;
        // A check under a name that no tree has, such as `cargo-nextest` for
        // `nextest`, gets the oldest tree, which stands for every check, or the
        // paths of all trees.
        let own = trees.named.get(name).or(trees.unnamed.as_ref());
        let of: Vec<&String> = match own {
            Some(tree) => vec![tree],
            None => trees.named.values().collect(),
        };
        if of.is_empty() {
            return None;
        }
        let mut paths = BTreeSet::new();
        for tree in of {
            paths.extend(now.changed_since(tree).ok()?);
        }
        Some(bounded(paths))
    };
    Some(ReportedChecks {
        ran: names.ran.clone(),
        carried: names
            .carried
            .iter()
            .map(|name| CarriedCheck {
                name: name.clone(),
                changed: changed(name).unwrap_or_else(unknown),
            })
            .collect(),
    })
}
