//! FOR-FR-OHEK: `get_run_change_facts`, the figures of one run that a decision
//! card shows: the size of the change, the passes, and the state of the checks.
//! It reads the run store and the last read of the watch alone, so it changes no
//! file and contacts no network.

use serde::Serialize;
use tauri::Runtime;

use super::orchestrator::oplog::Op;
use super::FactoryError;
use crate::graduation::GraduationRun;
use crate::logging::BUFFER;
use crate::runtime::AppHandle;

/// FOR contract surface: the run store holds no such run.
const ERR_UNKNOWN_RUN: &str = "unknown_run";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecksState {
    Passed,
    Failed,
    Running,
    Unknown,
}

/// The checks of the pull request, and the names of those that failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChecksFact {
    pub state: ChecksState,
    pub failed: Vec<String>,
}

/// FOR-FR-OHEK contract surface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RunChangeFacts {
    pub files: usize,
    pub added: usize,
    pub removed: usize,
    pub passes: usize,
    pub checks: ChecksFact,
}

/// The state of the checks from the last read of the pull request, the read that
/// the merge state is computed from (FMR-FR-FWGM). A read that is missing, that
/// is about another head, or that does not hold every check proves nothing, so
/// it never gives `passed`.
fn checks_of(run: &GraduationRun) -> ChecksFact {
    let of = |state| ChecksFact { state, failed: Vec::new() };
    let read = run.assist.as_ref().and_then(|assist| assist.read.as_ref());
    let Some(read) = read.filter(|r| run.pushed_head.as_deref() == Some(r.head_sha.as_str()))
    else {
        return of(ChecksState::Unknown);
    };
    if !read.failed_checks.is_empty() || read.author_checks {
        let failed = read.failed_checks.iter().map(|check| check.name.clone()).collect();
        return ChecksFact { state: ChecksState::Failed, failed };
    }
    if read.pending_checks || read.running_checks {
        return of(ChecksState::Running);
    }
    if read.unreadable_checks || read.checks_cut || read.check_count == 0 {
        return of(ChecksState::Unknown);
    }
    of(ChecksState::Passed)
}

pub fn run_change_facts_impl<R: Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<RunChangeFacts, FactoryError> {
    let op = Op::start(app, &BUFFER, "get_run_change_facts");
    super::settings::project_root(app).map_err(|e| op.refuse(e))?;
    let run = crate::graduation::load_run(app, run_id).map_err(|_| {
        op.refuse(FactoryError::new(ERR_UNKNOWN_RUN, "The project has no run with this id."))
    })?;
    let facts = super::run_facts::facts_of(&run, super::run_facts::changed_paths(app, &run));
    let out = RunChangeFacts {
        files: facts.changed_paths.len(),
        added: facts.changed_paths.iter().map(|p| p.added).sum(),
        removed: facts.changed_paths.iter().map(|p| p.removed).sum(),
        passes: facts.passes.len(),
        checks: checks_of(&run),
    };
    op.done(crate::log_fields! {
        "runId" => run_id,
        "files" => out.files,
        "passes" => out.passes,
        "failedChecks" => out.checks.failed.len(),
    });
    Ok(out)
}

/// FOR-FR-OHEK: `"get run change facts (run_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_run_change_facts(
    app: AppHandle,
    run_id: String,
) -> Result<RunChangeFacts, FactoryError> {
    run_change_facts_impl(&app, &run_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::github::tests::fake::Harness;
    use crate::graduation::{FailedCheck, PullRequestRead};

    // FOR-FR-OHEK: the state of the checks. What is not known is never a pass.
    #[test]
    fn the_checks_have_one_state() {
        use ChecksState::*;
        type Change = fn(&mut GraduationRun);
        fn read(run: &mut GraduationRun) -> &mut PullRequestRead {
            run.assist.get_or_insert_default().read.get_or_insert_default()
        }
        let cases: [(&str, Change, ChecksState, &[&str]); 10] = [
            ("each check passed", |_| {}, Passed, &[]),
            (
                "one failed while another runs",
                |r| {
                    let check = FailedCheck { name: "ui-tests".into(), ..Default::default() };
                    read(r).failed_checks = vec![check];
                    read(r).running_checks = true;
                },
                Failed,
                &["ui-tests"],
            ),
            ("the author must settle one", |r| read(r).author_checks = true, Failed, &[]),
            ("one waits", |r| read(r).pending_checks = true, Running, &[]),
            ("one runs", |r| read(r).running_checks = true, Running, &[]),
            ("a cut list", |r| read(r).checks_cut = true, Unknown, &[]),
            ("no check", |r| read(r).check_count = 0, Unknown, &[]),
            ("GitHub refused a source", |r| read(r).unreadable_checks = true, Unknown, &[]),
            ("another head", |r| r.pushed_head = Some("h2".into()), Unknown, &[]),
            ("no read", |r| r.assist = None, Unknown, &[]),
        ];
        for (name, change, state, failed) in cases {
            let mut run = GraduationRun::new_for_test("g1", "d1", "2026-12-01T09:00:00Z");
            run.pushed_head = Some("h1".into());
            *read(&mut run) =
                PullRequestRead { head_sha: "h1".into(), check_count: 3, ..Default::default() };
            change(&mut run);
            let found = checks_of(&run);
            assert_eq!((found.state, found.failed), (state, owned(failed)), "{name}");
        }
    }

    fn owned(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    // FOR-FR-OHEK: an unknown run is a typed error, and the wire has the shape
    // that the card reads.
    #[test]
    fn an_unknown_run_is_refused_and_the_wire_is_the_contract() {
        let h = Harness::new();
        assert_eq!(run_change_facts_impl(&h.handle(), "nope").unwrap_err().code, "unknown_run");
        let checks = ChecksFact { state: ChecksState::Failed, failed: owned(&["ci"]) };
        let facts = RunChangeFacts { files: 2, added: 30, removed: 4, passes: 1, checks };
        assert_eq!(
            serde_json::to_value(facts).unwrap(),
            serde_json::json!({
                "files": 2, "added": 30, "removed": 4, "passes": 1,
                "checks": { "state": "failed", "failed": ["ci"] },
            })
        );
    }
}
