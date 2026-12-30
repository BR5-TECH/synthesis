//! What the drift run writes into its check (DRF-FR-CDVO, DRF-FR-DMRS,
//! DRF-FR-FDKW). The run drives the turns (`crate::graduation::driver`), and each
//! function here is one durable step of the check.

use std::collections::BTreeSet;

use tauri::{AppHandle, Runtime};

use super::answers::{AgentDifference, Findings};
use super::history::{changes_quoted_hld, commit_facts, proof_of};
use super::model::{Decision, Difference, EndReason, Kind, Part, SpecificationCheck, StoredCheck};
use super::progress::{Next, PartOutcome};
use super::sources::Sources;
use super::text::text_hash;
use super::{change_check, load_home};
use crate::factory::FactoryError;
use crate::graduation::{GraduationRun, GraduationRunState};

/// The check of a run, as it is stored now.
pub fn check_of<R: Runtime>(
    app: &AppHandle<R>,
    check_id: &str,
) -> Result<StoredCheck, FactoryError> {
    let (_, file) = load_home(app)?;
    file.check(check_id).cloned().ok_or_else(super::unknown_check)
}

/// DRF-FR-TYFD: the run was dispatched, at the commit of its checkout.
pub fn started<R: Runtime>(
    app: &AppHandle<R>,
    check_id: &str,
    commit: &str,
) -> Result<(), FactoryError> {
    change_check(app, check_id, |check| {
        check.commit = Some(commit.to_string());
        check.started_at.get_or_insert_with(crate::notes::now_rfc3339);
        check.ended_at = None;
    })
}

/// DRF-FR-XQZZ: the parts of the scope step.
pub fn scoped<R: Runtime>(
    app: &AppHandle<R>,
    check_id: &str,
    parts: Vec<Part>,
) -> Result<(), FactoryError> {
    change_check(app, check_id, |check| check.take_parts(parts))
}

/// DRF-FR-SNGH: a part whose turn failed.
pub fn part_failed<R: Runtime>(
    app: &AppHandle<R>,
    check_id: &str,
    at: usize,
    cause: &str,
) -> Result<(), FactoryError> {
    change_check(app, check_id, |check| check.fail_part(at, cause))
}

/// DRF-FR-NYEK: the reason of the end, written before the run completes.
pub fn ended<R: Runtime>(
    app: &AppHandle<R>,
    check_id: &str,
    end: EndReason,
) -> Result<(), FactoryError> {
    change_check(app, check_id, |check| check.end = Some(end))
}

/// DRF-FR-FDKW: the name of the task whose run made `commit`: a commit of the
/// run, or the commit with which GitHub merged its pull request.
fn task_of_commit(runs: &[GraduationRun], commit: &str, subject: &str) -> Option<String> {
    let merged = |run: &GraduationRun| {
        run.pull_request.as_ref().is_some_and(|held| {
            held.state == crate::graduation::PullRequestState::Merged
                && subject.ends_with(&format!("(#{})", held.number))
        })
    };
    runs.iter()
        .find(|run| {
            run.commits.iter().any(|made| made == commit)
                || run.landings.iter().any(|landing| landing.commit == commit)
                || merged(run)
        })
        .map(|run| run.input.task_name.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// DRF-FR-KUOZ, DRF-FR-FDKW: the kind and the decision of a difference. Without
/// a proof, an old text is a question for the author.
pub(super) fn proved(
    found: AgentDifference,
    sources: &Sources,
    runs: &mut dyn FnMut() -> std::rc::Rc<Vec<GraduationRun>>,
) -> Difference {
    let (named, minor) = (found.decision_commit.clone(), found.minor);
    let mut difference = found.into_difference();
    if difference.kind != Kind::OldText {
        // DRF-FR-TESQ: the application proves the terms of a small one.
        if minor && difference.can_be_small() {
            difference.kind = Kind::Small;
        } else if difference.kind == Kind::Small {
            difference.kind = Kind::YourCall;
        }
        return difference;
    }
    // Without such an edit, the text that is behind is no text of the HLD.
    let proof = changes_quoted_hld(sources, &difference.sides, &difference.answers.built.edits)
        .then(|| proof_of(sources, &difference.sides, named.as_deref()))
        .flatten();
    difference.decision = proof.and_then(|commit| {
        let (subject, at) = commit_facts(sources, commit)?;
        let commit = commit.to_string();
        let name = task_of_commit(&runs(), &commit, &subject).unwrap_or(subject);
        Some(Decision { name, commit, at })
    });
    if difference.decision.is_none() {
        difference.kind = Kind::YourCall;
    }
    difference
}

/// The runs of the project, read one time and only where a decision asks for them.
pub(super) fn runs_of<R: Runtime>(
    app: &AppHandle<R>,
) -> impl FnMut() -> std::rc::Rc<Vec<GraduationRun>> + '_ {
    let mut held: Option<std::rc::Rc<Vec<GraduationRun>>> = None;
    move || {
        held.get_or_insert_with(|| {
            let queue = crate::graduation::project_queue(app);
            std::rc::Rc::new(queue.map(|q| q.runs).unwrap_or_default())
        })
        .clone()
    }
}

/// What one part left, for the record of the step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartReport {
    pub added: usize,
    pub old_text: usize,
}

/// DRF-FR-CDVO: keep what a part gave after its last turn, with the specifications
/// that were read for it (DRF-FR-DMRS). `known` are the earlier ones that it found again
/// (DRF-FR-BVEA).
pub fn part_checked<R: Runtime>(
    app: &AppHandle<R>,
    check_id: &str,
    at: usize,
    compared: &Findings,
    (confirmed, known): (Vec<AgentDifference>, BTreeSet<String>),
    dropped: usize,
    sources: &Sources,
) -> Result<PartReport, FactoryError> {
    let mut runs = runs_of(app);
    let differences: Vec<Difference> =
        confirmed.into_iter().map(|found| proved(found, sources, &mut runs)).collect();
    let old_text = differences.iter().filter(|d| d.kind == Kind::OldText).count();
    let read: BTreeSet<String> =
        compared.read_paths.iter().filter_map(|path| sources.project_path(path)).collect();
    let outcome = PartOutcome {
        differences,
        more: compared.more,
        dropped,
        not_checked: compared.not_checked.clone(),
        planned: compared.planned,
        known,
    };
    let home = super::home(app)?;
    let added = super::update(&home, |file| {
        let check = file.check_mut(check_id).ok_or_else(super::unknown_check)?;
        let added = check.finish_part(at, outcome);
        let part = check.parts.get(at).cloned().unwrap_or_default();
        let commit = check.commit.clone().unwrap_or_default();
        // DRF-FR-DMRS: a part that has more was not checked whole, so its
        // specifications keep their last check.
        if part.state == super::model::PartState::Checked {
            for path in part.specifications.iter().filter(|path| read.contains(*path)) {
                let Some(text) = sources.text(path) else { continue };
                file.specifications.insert(
                    path.clone(),
                    SpecificationCheck {
                        commit: commit.clone(),
                        text_hash: text_hash(&text),
                        at: crate::notes::now_rfc3339(),
                    },
                );
            }
        }
        Ok(added)
    })?;
    super::emit_changed(app, check_id);
    Ok(PartReport { added, old_text })
}

/// The next step of the check of a run.
pub fn next<R: Runtime>(app: &AppHandle<R>, check_id: &str) -> Result<Next, FactoryError> {
    check_of(app, check_id).map(|check| check.next())
}

/// DRF-FR-VBVF: the run of a check moved to another state. Called after the run
/// is stored.
///
/// DRF-FR-HAVS: the first change to a terminal state tells the agent.
pub fn on_run_changed<R: Runtime>(app: &AppHandle<R>, check_id: &str, run: GraduationRunState) {
    let stored = if run.is_terminal() {
        let ended = change_check(app, check_id, |check| {
            let first = check.ended_at.is_none();
            check.ended_at.get_or_insert_with(crate::notes::now_rfc3339);
            first.then(|| check.clone())
        });
        ended.map(|first| {
            if let Some(check) = first {
                super::ending::tell_later(app, &check, run);
            }
        })
    } else {
        super::emit_changed(app, check_id);
        Ok(())
    };
    if let Err(e) = stored {
        crate::logging::log_warn(
            app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "drift check could not follow its run",
            crate::log_fields! { "check_id" => check_id, "code" => &e.code },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // DRF-FR-FDKW: the decision has the name of the task whose run made the
    // commit, or whose pull request the commit merged.
    #[test]
    fn a_commit_has_the_name_of_the_task_whose_run_made_it() {
        use crate::graduation::{PullRequestState, RunPullRequest};
        let run = |name: &str, commit: &str, pull: Option<(u64, PullRequestState)>| {
            let mut run = GraduationRun::new_for_test(name, name, "2026-12-29T09:00:00Z");
            run.commits = vec![commit.to_string()];
            run.pull_request = pull.map(|(number, state)| RunPullRequest {
                number,
                url: String::new(),
                state,
                head: String::new(),
                base: String::new(),
                created_at: String::new(),
                state_checked_at: String::new(),
            });
            run
        };
        let runs = [
            run("Pull requests", "c1", Some((7, PullRequestState::Merged))),
            run("Teams", "c2", Some((8, PullRequestState::Closed))),
            run(" ", "c3", None),
        ];
        for (commit, subject, expected) in [
            ("c2", "a commit of the run", Some("Teams")),
            ("m1", "Open a pull request (#7)", Some("Pull requests")),
            ("m2", "Never merged (#8)", None),
            ("m3", "Another one (#17)", None),
            ("c3", "a run with no task", None),
        ] {
            assert_eq!(task_of_commit(&runs, commit, subject).as_deref(), expected, "{subject}");
        }
    }
}
