//! The commands of the delegation card (DLG-FR-FXKB, DLG-FR-KWYI). A cancel
//! ends the task in the record. The delegating turn reads that and stops the
//! sub-agent.

use super::record::{self, DelegatedTaskState, Delegation};
use super::Delegations;
use crate::fs::RootFs;
use crate::logging::{log_info, log_warn, Domain, BUFFER};
use crate::project_scope::ProjectStores as _;
use crate::remote_delegation::RemoteJobs;

pub const ERR_DELEGATION_NOT_FOUND: &str = "delegation_not_found";
pub const ERR_TASK_NOT_FOUND: &str = "task_not_found";

/// DLG-FR-FXKB, DLG-FR-PIGN: the records of one discussion. A record that runs
/// now reads its live state, and any other task that was not ended reads as
/// interrupted.
fn list_impl(
    delegations: &Delegations,
    store: &RootFs,
    discussion_id: &str,
    unreadable: impl Fn(&str, &str),
) -> Result<Vec<Delegation>, String> {
    let listing = record::list(store, discussion_id)?;
    for skipped in &listing.unreadable {
        unreadable(&skipped.id, &skipped.error);
    }
    Ok(listing
        .records
        .into_iter()
        .map(|stored| match delegations.get(&stored.id) {
            Some(run) => run.snapshot(),
            None => stored.interrupted(),
        })
        .collect())
}

/// DLG-FR-KWYI: cancel one task, or with no `task_id` every task that is not
/// ended. A task that has ended does not change.
fn cancel_impl(
    delegations: &Delegations,
    store: &RootFs,
    delegation_id: &str,
    task_id: Option<&str>,
    unreadable: impl Fn(&str, &str),
) -> Result<Delegation, String> {
    let known = |record: &Delegation| match task_id {
        Some(id) if record.task(id).is_none() => Err(ERR_TASK_NOT_FOUND.to_string()),
        _ => Ok(()),
    };
    let Some(run) = delegations.get(delegation_id) else {
        let stored = record::load(store, delegation_id)
            .unwrap_or_else(|error| {
                unreadable(delegation_id, &error);
                None
            })
            .ok_or_else(|| ERR_DELEGATION_NOT_FOUND.to_string())?;
        known(&stored)?;
        return Ok(stored.interrupted());
    };
    let record = run.snapshot();
    known(&record)?;
    for task in record.tasks.iter().filter(|t| task_id.is_none_or(|id| t.id == id)) {
        run.end(&task.id, DelegatedTaskState::Cancelled, None, None);
    }
    Ok(run.snapshot())
}

/// A record that does not read is left out, and the log says which and why.
fn log_unreadable<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> impl Fn(&str, &str) + '_ {
    move |delegation, error| {
        // A rejected id can be any text of the caller, so it is not logged.
        let id = if record::is_valid_id(delegation) { delegation } else { "invalid" };
        log_warn(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "a delegation record could not be read",
            crate::log_fields! { "delegationId" => id, "error" => error },
        );
    }
}

/// The store of the open project, or the typed `no_project_open`.
fn store_of(project: &crate::project::ProjectState) -> Result<RootFs, String> {
    project.anchor().ok_or_else(|| crate::agents::ERR_NO_PROJECT_OPEN.to_string())?;
    project.require_store()
}

/// Log a refusal of a command, and pass the result on.
fn logged<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    subject: &str,
    result: Result<T, String>,
) -> Result<T, String> {
    result.inspect_err(|error| {
        // A rejected id can be any text of the caller, so it is not logged.
        let id = if record::is_valid_id(subject) { subject } else { "invalid" };
        log_warn(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "a delegation command failed",
            crate::log_fields! { "id" => id, "error" => error },
        );
    })
}

fn log_cancel<R: tauri::Runtime>(app: &tauri::AppHandle<R>, delegation: &str, one_task: bool) {
    log_info(
        app,
        &BUFFER,
        &[Domain::Ai],
        "the author asked to cancel delegated work",
        crate::log_fields! { "delegationId" => delegation, "oneTask" => one_task },
    );
}

/// The record as a surface gets it: the live one of a remote job, where there
/// is one, with no protocol state.
fn surface_of(remote: &RemoteJobs, record: Delegation) -> Delegation {
    remote.get(&record.id).unwrap_or(record).public()
}

/// `"list delegations"` (DLG-FR-FXKB).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_delegations<R: tauri::Runtime>(
    discussion_id: String,
    app: tauri::AppHandle<R>,
    delegations: crate::project_scope::Scoped<'_, Delegations>,
    project: crate::project_scope::Scoped<'_, crate::project::ProjectState>,
) -> Result<Vec<Delegation>, String> {
    let remote = app.project_store::<RemoteJobs>();
    let listed = store_of(&project)
        .and_then(|store| list_impl(&delegations, &store, &discussion_id, log_unreadable(&app)))
        .map(|records| records.into_iter().map(|r| surface_of(&remote, r)).collect());
    logged(&app, &discussion_id, listed)
}

/// `"cancel delegated task"` (DLG-FR-KWYI).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn cancel_delegated_task<R: tauri::Runtime>(
    delegation_id: String,
    task_id: String,
    app: tauri::AppHandle<R>,
    delegations: crate::project_scope::Scoped<'_, Delegations>,
    project: crate::project_scope::Scoped<'_, crate::project::ProjectState>,
) -> Result<Delegation, String> {
    log_cancel(&app, &delegation_id, true);
    let remote = app.project_store::<RemoteJobs>();
    let cancelled = remote.cancel(&delegation_id, Some(&task_id)).unwrap_or_else(|| {
        store_of(&project).and_then(|store| {
            let unreadable = log_unreadable(&app);
            cancel_impl(&delegations, &store, &delegation_id, Some(&task_id), unreadable)
        })
    });
    let cancelled = cancelled.map(Delegation::public);
    logged(&app, &delegation_id, cancelled)
}

/// `"cancel delegation"` (DLG-FR-KWYI).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn cancel_delegation<R: tauri::Runtime>(
    delegation_id: String,
    app: tauri::AppHandle<R>,
    delegations: crate::project_scope::Scoped<'_, Delegations>,
    project: crate::project_scope::Scoped<'_, crate::project::ProjectState>,
) -> Result<Delegation, String> {
    log_cancel(&app, &delegation_id, false);
    let remote = app.project_store::<RemoteJobs>();
    let cancelled = remote.cancel(&delegation_id, None).unwrap_or_else(|| {
        store_of(&project).and_then(|store| {
            cancel_impl(&delegations, &store, &delegation_id, None, log_unreadable(&app))
        })
    });
    let cancelled = cancelled.map(Delegation::public);
    logged(&app, &delegation_id, cancelled)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;
    use crate::delegation::record::DelegatedTask;
    use crate::delegation::DelegationRun;

    fn record() -> Delegation {
        Delegation {
            id: "d1".into(),
            discussion_id: "c".into(),
            turn_id: "turn-1".into(),
            coordinator: "lead".into(),
            created_at: crate::notes::now_rfc3339(),
            tasks: vec![
                DelegatedTask::queued("a".into(), "arch".into(), "A".into()),
                DelegatedTask::queued("b".into(), "sec".into(), "B".into()),
            ],
        }
    }

    // DLG-FR-KWYI: a cancel of one task leaves the other, a cancel of the
    // delegation ends the rest, and an unknown id is refused.
    #[test]
    fn a_cancel_ends_one_task_or_all_of_them() {
        let dir = tempfile::tempdir().unwrap();
        let store = RootFs::for_root(dir.path());
        let delegations = Delegations::default();
        let run =
            DelegationRun::start(record(), store.clone(), Box::new(|_| {}), Box::new(|_, _| {}))
                .unwrap();
        run.begin("a", Duration::from_secs(60));
        delegations.insert(Arc::new(run));
        let states = |d: &Delegation| d.tasks.iter().map(|t| t.state).collect::<Vec<_>>();

        let cancel = |id: &str, task| cancel_impl(&delegations, &store, id, task, |_, _| {});
        let one = cancel("d1", Some("a")).unwrap();
        assert_eq!(states(&one), [DelegatedTaskState::Cancelled, DelegatedTaskState::Queued]);
        let all = cancel("d1", None).unwrap();
        assert_eq!(states(&all), [DelegatedTaskState::Cancelled, DelegatedTaskState::Cancelled]);

        let refused = |id: &str, task| cancel(id, task).unwrap_err();
        assert_eq!(refused("d1", Some("z")), ERR_TASK_NOT_FOUND);
        assert_eq!(refused("d9", None), ERR_DELEGATION_NOT_FOUND);
    }

    // DLG-FR-PIGN: after a restart there is no live run, so an unfinished task
    // reads as interrupted.
    #[test]
    fn a_stored_record_with_no_run_reads_interrupted() {
        let dir = tempfile::tempdir().unwrap();
        let store = RootFs::for_root(dir.path());
        record::save(&store, &record()).unwrap();
        let listed = list_impl(&Delegations::default(), &store, "c", |_, _| {}).unwrap();
        assert!(listed[0].tasks.iter().all(|t| t.state == DelegatedTaskState::Interrupted));
    }
}
