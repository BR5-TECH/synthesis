//! Merging a stream into its base branch: the check Git makes first, and the
//! handoff of a conflict to a merge run (`WKS-work-streams.md`,
//! `GRB-graduation-rebase.md`).
//!
//! **Git settles what Git can settle.** The request merges the two branches in
//! memory under the repository update guard. A merge that is clean, and a stream
//! that holds nothing its base does not, finish here, with no run and no durable
//! record. A merge Git cannot settle leaves both branches and both working
//! copies exactly as they were, captures the merge snapshot, and creates a merge
//! graduation run, which is the only durable record of that merge. Everything
//! after the handoff is the run's: its queue, its passes, its review and its
//! apply.
//!
//! In OpenSpec mode the request first archives, on the stream branch, each
//! OpenSpec change that the stream built (WKS-FR-PXYH, `OAR-openspec-archive.md`).

use crate::project_scope::context::JoinLogged;
use crate::project_scope::ProjectStores;

use super::commands::{
    announce, project_key, project_root, refuse, store, store_fs, stream_has_live_run,
};
use super::merge_progress::MergeProgress;
use super::*;
use crate::graduation::MergeRunRequest;
use crate::log_fields;
use crate::logging::{self, Domain};
use crate::openspec::Refusal;

/// Read one stream of the open project, or the typed refusal.
///
/// WKS-FR-ZBHL: the project is checked before the stream, so a project outside
/// Git is told that rather than told the stream is unknown.
fn stream_of<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
) -> Result<WorkStream, String> {
    let root = project_root(app)?;
    git::primary_repo(&root)?;
    let fs = store_fs(app)?;
    let store = store(app)?;
    let key = project_key(app);
    store::read_stream(&fs, &store, stream_id)
        .filter(|stream| stream.project_key == key)
        .ok_or_else(|| {
            refuse(app, "work stream not found", stream_id, ERR_UNKNOWN_STREAM.to_string())
        })
}

/// WKS-FR-GKPX: merge a stream into the branch it came from.
///
/// Answers when the check has settled. The check is Git work on the author's
/// repository, so it runs off the thread that serves the window.
///
/// OFP-FR-QLQJ: `change_not_archivable` and `archive_failed` reject as an
/// `OpenSpecFailure` object; every other refusal is its typed code.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn merge_work_stream<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    stream_id: String,
    publication: StreamMergePublication,
) -> Result<StreamMergeResult, Refusal> {
    crate::project_scope::context::spawn_blocking(move || {
        merge_work_stream_blocking(&app, &stream_id, publication)
    })
    .await
    .join_logged(&crate::logging::Unpublished, "streams::merge_handoff::merge_work_stream")
    .map_err(|error| Refusal::Code(format!("the merge check did not finish: {error}")))?
}

/// The request itself, on the calling thread.
pub(crate) fn merge_work_stream_blocking<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    publication: StreamMergePublication,
) -> Result<StreamMergeResult, Refusal> {
    merge_work_stream_pointed(app, stream_id, publication, &[])
}

/// GSM-FR-ANVO: the request, where the merge records `pointers` (a
/// project-relative submodule path and a commit) for the submodules that a
/// Factory merge merged first.
pub(crate) fn merge_work_stream_pointed<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    publication: StreamMergePublication,
    pointers: &[(String, git2::Oid)],
) -> Result<StreamMergeResult, Refusal> {
    let stream = stream_of(app, stream_id)?;
    // WKS-FR-GKPX: refused while a run of the stream has not ended, a merge run
    // included.
    if stream_has_live_run(app, &stream) {
        return Err(refuse(
            app,
            "work stream merge refused",
            stream_id,
            ERR_STREAM_BUSY.to_string(),
        )
        .into());
    }

    // WKS-FR-WUUH: the main branch write check of the base branch, before
    // anything is written or built.
    crate::git::write_guard::commands::require_branch_write(
        app,
        &project_root(app)?,
        Some(&stream.base_branch),
        "merge_work_stream",
    )
    .map_err(|reason| Refusal::from(refuse(app, "work stream merge refused", stream_id, reason)))?;

    // A test stands another request between the check above and the guard below.
    #[cfg(test)]
    before_guard::run();

    // WKS-FR-HLGN / WKS-FR-TSOA: the repository update guard. One merge check or
    // one update runs in a repository at a time.
    let state = app.try_project_store::<StreamState>();
    let hold = match state.as_ref() {
        Some(state) => match state.begin_repository_update(stream_id, Reconciliation::Merge) {
            Ok(hold) => Some(hold),
            Err(reason) => {
                return Err(refuse(app, "work stream merge refused", stream_id, reason).into())
            }
        },
        None => None,
    };
    // A second request that passed the check above before the first one held the
    // guard would hand off a second run, so the check is made again under it.
    let stream = stream_of(app, stream_id)?;
    if stream_has_live_run(app, &stream) {
        return Err(refuse(
            app,
            "work stream merge refused",
            stream_id,
            ERR_STREAM_BUSY.to_string(),
        )
        .into());
    }
    let progress = MergeProgress::begin(app, &stream.name);
    logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[Domain::Backend],
        "work stream merge check started",
        log_fields! {
            "stream_id" => stream_id.to_string(),
            "base_branch" => stream.base_branch.clone(),
        },
    );

    let settled = check(app, &stream, &publication, pointers);

    // The guard is released before the queue is offered a dispatch: the claim of
    // a run is refused while a merge or an update of its stream holds the guard
    // (WKS-FR-RQVM), and a run offered a slot under it would wait for the next
    // change to be offered another. OFP-FR-ETEN: the merge notice of a refusal
    // comes after the release too, because the start of its repair run takes
    // the graduation write guard, which is not reentrant.
    drop(progress);
    drop(hold);
    let result = match settled {
        Ok(result) => result,
        Err(refusal) => return Err(refuse_merge(app, stream_id, refusal)),
    };
    announce(app, &stream.project_key);
    if matches!(result, StreamMergeResult::Conflicted { .. }) {
        crate::graduation::advance_stream_queue(app, stream_id);
    }
    Ok(result)
}

/// WKS-FR-YTJY, OFP-FR-ETEN, OFP-FR-MQGG: a refusal of the merge, with the
/// merge notice of a content refusal of its archive step on it. The caller
/// holds no guard.
fn refuse_merge<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    refusal: Refusal,
) -> Refusal {
    let refusal = match refusal {
        Refusal::OpenSpec(mut failure) => {
            if let Some(change) = failure.change.clone() {
                crate::openspec_archive::give_merge_notice(app, stream_id, &change, &failure)
                    .apply_to(&mut failure);
            }
            Refusal::OpenSpec(failure)
        }
        other => other,
    };
    // The record holds the line form, which holds no diagnostic.
    refuse(app, "work stream merge refused", stream_id, refusal.to_string());
    refusal
}

/// The Git half of the request, under the guard.
fn check<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream: &WorkStream,
    publication: &StreamMergePublication,
    pointers: &[(String, git2::Oid)],
) -> Result<StreamMergeResult, Refusal> {
    let buffer = &crate::logging::BUFFER;
    let root = project_root(app)?;
    let main = git::primary_repo(&root)?;
    // The merge writes into the tree that holds the base branch, which need not
    // be the primary worktree: a stream's base is whatever the author stood on
    // when they made it.
    let base_repo = git::worktree_holding(&main, &stream.base_branch);
    let base_worktree =
        base_repo.as_ref().and_then(|repo| repo.workdir().map(std::path::PathBuf::from));
    let members: Vec<String> = pointers.iter().map(|(path, _)| path.clone()).collect();
    merge::refuse_dirty_except(&stream.worktree(), base_worktree.as_deref(), &members)?;

    let mut prepared = merge::prepare_pointed(&main, stream, pointers)?;
    if prepared.up_to_date {
        logging::log_info(
            app,
            buffer,
            &[Domain::Backend],
            "work stream merge found nothing to merge",
            log_fields! { "stream_id" => stream.id.clone() },
        );
        return Ok(StreamMergeResult::NothingToMerge);
    }

    // WKS-FR-PXYH, OAR-FR-SEQU: the archive step, after the clean check and
    // after the merge found work to merge, and before the merge is prepared.
    // A refusal of the step is a refusal of the merge (WKS-FR-YTJY), and an
    // archive commit stays on the stream on every later outcome (OAR-FR-OQVF).
    let archived = crate::openspec_archive::archive_stream_changes(app, stream)?;
    if !archived.is_empty() {
        // The stream branch holds the archive commits now, so the merge is
        // prepared from its new tip.
        prepared = merge::prepare_pointed(&main, stream, pointers)?;
    }

    if prepared.conflicted_paths.is_empty() {
        let commit = merge::apply(&main, base_repo.as_ref(), stream, &mut prepared, publication)?;
        // WKS-FR-JXPV / GRD-FR-UXXF: the stream's completed draft runs land on
        // the base branch in the operation that applied the result. The commit
        // is the merge commit, or the base tip for an `uncommitted` result.
        let landed = commit.clone().unwrap_or_else(|| prepared.base_oid.to_string());
        crate::graduation::record_stream_landings(app, &stream.id, &stream.base_branch, &landed);
        crate::graduation::archive_failed_merges(app, &stream.id);
        logging::log_info(
            app,
            buffer,
            &[Domain::Backend],
            "work stream merged",
            log_fields! {
                "stream_id" => stream.id.clone(),
                "paths" => prepared.merged_paths.len() as i64,
                "committed" => commit.is_some(),
            },
        );
        return Ok(StreamMergeResult::Merged {
            merged_paths: prepared.merged_paths.clone(),
            commit,
            archived,
        });
    }

    // GRB-FR-QIHE: an `uncommitted` publication applies into the worktree that
    // holds the base branch. Where none does, the apply could never land, so the
    // request is refused now and no run is made for it.
    if base_repo.is_none() && matches!(publication, StreamMergePublication::Uncommitted) {
        return Err(ERR_BASE_NOT_CHECKED_OUT.into());
    }

    // WKS-FR-UCMR: a conflict no text turn can reconcile is refused before the
    // preflight, so it is not told as a machine that cannot execute an agent.
    merge_snapshot::refuse_unsupported_between(&main, prepared.base_oid, prepared.stream_oid)?;

    // GSU-FR-GLVQ: a machine that cannot execute an agent costs no run, so the
    // preflight is asked before anything is captured or created. A clean merge
    // needs no agent and never reaches it.
    crate::graduation::image_preflight(app)?;

    let run_id = crate::graduation::new_run_id();
    let snapshot = merge_snapshot::capture(&main, prepared.base_oid, prepared.stream_oid, &run_id)?;
    let request = MergeRunRequest {
        run_id: run_id.clone(),
        project_key: stream.project_key.clone(),
        stream_id: stream.id.clone(),
        stream_name: stream.name.clone(),
        stream_branch: stream.branch.clone(),
        base_branch: stream.base_branch.clone(),
        base_tip: prepared.base_oid.to_string(),
        stream_tip: prepared.stream_oid.to_string(),
        merge_base: snapshot.merge_base.to_string(),
        snapshot_commit: snapshot.commit.to_string(),
        publication: publication.clone(),
        changed_paths: snapshot.changed_paths.clone(),
        unresolved_paths: snapshot.unresolved_paths.clone(),
        conflicts: snapshot.conflicts.clone(),
        pull: None,
    };
    match crate::graduation::enqueue_merge_run(app, request) {
        Ok(run) => {
            logging::log_info(
                app,
                buffer,
                &[Domain::Backend],
                "work stream merge handed to a run",
                log_fields! {
                    "stream_id" => stream.id.clone(),
                    "run_id" => run.id.clone(),
                    "unresolved" => snapshot.unresolved_paths.len() as i64,
                },
            );
            Ok(StreamMergeResult::Conflicted {
                run_id: run.id,
                conflicted_paths: snapshot.unresolved_paths,
                archived,
            })
        }
        Err(reason) => {
            // The snapshot belongs to a run that does not exist, so it goes.
            if let Err(release) = merge_snapshot::release_ref(&main, &run_id) {
                logging::log_warn(
                    app,
                    buffer,
                    &[Domain::Backend],
                    "work stream merge could not remove an unused snapshot",
                    log_fields! { "stream_id" => stream.id.clone(), "reason" => release },
                );
            }
            Err(reason.into())
        }
    }
}

/// A seam for tests: what another request does after this one passed its first
/// check of the stream's runs and before it takes the repository update guard.
/// The hook belongs to the calling thread, so tests do not meet each other.
#[cfg(test)]
pub(crate) mod before_guard {
    use std::cell::RefCell;

    thread_local! {
        static HOOK: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    }

    /// Set what runs at the seam on this thread.
    pub(crate) fn set(hook: impl Fn() + 'static) {
        HOOK.with(|slot| *slot.borrow_mut() = Some(Box::new(hook)));
    }

    pub(super) fn run() {
        // The hook is taken out while it runs, so it can call the request again.
        let hook = HOOK.with(|slot| slot.borrow_mut().take());
        if let Some(hook) = hook {
            hook();
        }
    }
}
