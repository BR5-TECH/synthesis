//! Accepting and rejecting a new-task proposal (DCP-FR-KOOA, DCP-FR-AQDM,
//! DCP-FR-FZEP, DCP-FR-PDCP, DCP-FR-EEDK, DCP-FR-EJWZ).
//!
//! The Tauri commands and `crate::tools::decide_task_changes` both call the
//! functions here, so a decision by tool passes the same checks, emits the
//! same event, and appends the same decision comment (DCP-FR-EJWZ).

use crate::comments::{self, DiscussionTarget, Participant};
use crate::notes::{new_note_id, now_rfc3339};
use crate::task_proposals::{task_lock, thread_ref, ORIGIN_TASK_COMMENT, ORIGIN_TASK_DISCUSSION};

use super::*;

/// Which way a decision went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewTaskDecision {
    Accept,
    Reject,
}

/// DCP-FR-PDCP: the body of the decision comment. It states the decision, the
/// proposed name, the position and the total, and carries any feedback.
pub fn decision_body(
    decision: NewTaskDecision,
    proposal: &NewTaskProposal,
    feedback: Option<&str>,
) -> String {
    let (word, tail) = match decision {
        NewTaskDecision::Accept => ("Accepted", "The new change is created."),
        NewTaskDecision::Reject => ("Rejected", "No change is created."),
    };
    let mut body = format!(
        "{word} the proposed change “{}”, part {} of {}. {tail}",
        proposal.name, proposal.position, proposal.total
    );
    if let Some(text) = feedback.map(str::trim).filter(|t| !t.is_empty()) {
        body.push_str("\n\n");
        body.push_str(text);
    }
    body
}

/// DCP-FR-KOOA / DCP-FR-FZEP: decide one pending new-task proposal as the
/// participant `by`.
pub fn decide_new_task_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    proposal_id: &str,
    decision: NewTaskDecision,
    feedback: Option<&str>,
    by: &Participant,
) -> Result<NewTaskDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let operation = match decision {
        NewTaskDecision::Accept => "accept",
        NewTaskDecision::Reject => "reject",
    };
    let Some(found) = find(root, proposal_id) else {
        log_refusal(app, operation, "", ERR_PROPOSAL_NOT_FOUND);
        return Err(ERR_PROPOSAL_NOT_FOUND.into());
    };
    let task_id = found.task_id.clone();
    // DCP-FR-KUSI: the state check and the writes are one act per task, so
    // two acceptances never create two tasks from one proposal.
    let guard = task_lock(&task_id);
    let outcome = decide_locked(app, root, store, proposal_id, decision, feedback, by);
    drop(guard);
    match outcome {
        Ok(outcome) => {
            announce(app, &task_id, Some(&outcome.proposal), NewTaskChangeCause::Decided);
            Ok(outcome)
        }
        Err(reason) => {
            log_refusal(app, operation, &task_id, &reason);
            Err(reason)
        }
    }
}

/// DCP-FR-TZPN: a new task that takes over a part of an unpublished change
/// request is a task of the same feature, after the accepted task
/// with the next lower position. A refusal keeps the task and is logged.
fn keep_feature<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    record: &NewTaskProposal,
    created_id: &str,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    use crate::factory::orchestrator::{effects::LiveEffects, ops_publish, store};
    let feature = store::home(app).and_then(|home| store::load(&home)).ok().and_then(|state| {
        let of = state.unpublished.iter().find(|u| u.task_id == record.task_id)?;
        Some(of.feature_id.clone())
    });
    let Some(feature_id) = feature else { return };
    let buffer = &crate::logging::BUFFER;
    let kept = ops_publish::attach_task(app, buffer, &LiveEffects, &feature_id, created_id);
    if let Err(e) = kept {
        return log_refusal(app, "keep_feature", &record.task_id, &e.code);
    }
    let before = super::list_impl(root, &record.task_id)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.state == NewTaskState::Accepted && p.position < record.position)
        .max_by_key(|p| p.position)
        .and_then(|p| p.created_task_id);
    if let Some(before) = before {
        let after = vec![before];
        let _ = ops_publish::set_task_order(app, buffer, &LiveEffects, created_id, after);
    }
}

fn decide_locked<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    proposal_id: &str,
    decision: NewTaskDecision,
    feedback: Option<&str>,
    by: &Participant,
) -> Result<NewTaskDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let mut record = find(root, proposal_id).ok_or(ERR_PROPOSAL_NOT_FOUND)?;
    let task_id = record.task_id.clone();
    // DCP-FR-EEDK: decided once.
    if record.state != NewTaskState::Pending {
        return Err(ERR_ALREADY_DECIDED.into());
    }
    // DCP-FR-LTEZ.
    let original = require_open_original(app, root, &task_id)?;
    // The decision comment's conversation, checked before any write, so a
    // resolved conversation refuses with nothing changed.
    let target = DiscussionTarget::Task { task_id: task_id.clone() };
    // A thread that is gone does not hold the decision up: the decision lands
    // and its comment is absent (DCP contract surface, `comment_id`).
    let thread = comments::locate_discussion_of(store, &target, &record.thread_id);
    if thread.as_ref().is_some_and(|t| t.resolved) {
        return Err(ERR_DISCUSSION_RESOLVED.into());
    }
    let thread_found = thread.is_some();
    let (file_rel, origin_kind) = match thread.and_then(|t| t.fragment_target) {
        Some(fragment) => (Some(fragment.path), ORIGIN_TASK_COMMENT),
        None => (None, ORIGIN_TASK_DISCUSSION),
    };
    let dir = dir_of(root, &task_id)?;
    let now = now_rfc3339();

    let created = match decision {
        NewTaskDecision::Accept => {
            // DCP-FR-KOOA: in the folder that holds the original task now.
            let body = root
                .read_text(body_path(&dir, proposal_id))
                .map_err(|_| ERR_WRITE_FAILED.to_string())?;
            let folder =
                tasks::task_folder_of(root, &task_id).map_err(|_| ERR_WRITE_FAILED.to_string())?;
            let sequence = tasks::TaskSequence {
                set_id: record.set_id.clone(),
                position: record.position,
                total: record.total,
                original_task_id: task_id.clone(),
                original_name: original.name.clone(),
            };
            let created =
                tasks::create_task_with_prompt(root, &record.name, &folder, &body, sequence)
                    .map_err(|_| ERR_WRITE_FAILED.to_string())?;
            record.state = NewTaskState::Accepted;
            record.created_task_id = Some(created.task.id.clone());
            Some(created)
        }
        NewTaskDecision::Reject => {
            record.state = NewTaskState::Rejected;
            None
        }
    };
    record.decided_at = Some(now.clone());
    if root.write_toml_atomic(record_path(&dir, proposal_id), &record).is_err() {
        // DCP-FR-AQDM: a record that will not write takes the created task
        // back with it.
        if let Some(created) = &created {
            let _ = tasks::delete_task_impl(root, store, &created.task.id);
        }
        return Err(ERR_WRITE_FAILED.into());
    }
    tasks::git_storage::ensure_private_ignored(root);
    if let Some(created) = &created {
        // DCP-FR-ZDSP: the creation's "tasks changed" comes before this
        // module's own event.
        tasks::announce(app, tasks::TaskChange::to(&created.task.id, vec![created.file.clone()]));
        crate::synthesis_store::state::share_task(app, &created.task.id);
        keep_feature(app, root, &record, &created.task.id);
    }

    // DCP-FR-PDCP: one comment into the proposal's own thread, through the
    // human write path.
    let comment_id = new_note_id();
    let appended = if !thread_found {
        Err(comments::ERR_DISCUSSION_NOT_FOUND.to_string())
    } else {
        comments::add_comment_with_id(
            store,
            thread_ref(&task_id, file_rel.as_ref()),
            &record.thread_id,
            comment_id.clone(),
            decision_body(decision, &record, feedback),
            by,
            &now,
        )
    };
    let comment_id = match appended {
        Ok(thread) => {
            crate::agent_conversations::retire_recoverable_for_human_comment(
                app,
                &record.thread_id,
            );
            comments::emit_discussion_changed(app, &thread);
            Some(comment_id)
        }
        Err(reason) => {
            log_refusal(app, "decision_comment", &task_id, &reason);
            None
        }
    };
    Ok(NewTaskDecisionOutcome {
        proposal: record,
        created_task: created.map(|c| c.task),
        comment_id,
        origin_kind,
    })
}
