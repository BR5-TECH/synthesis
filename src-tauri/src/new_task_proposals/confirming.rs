//! Confirming a decomposition (DCP-FR-VLLP, DCP-FR-FAQQ, DCP-FR-ORTA,
//! DCP-FR-QINH).

use crate::comments::{self, DiscussionTarget, Participant};
use crate::notes::{new_note_id, now_rfc3339};
use crate::task_proposals::{task_lock, thread_ref};

use super::*;

/// DCP-FR-VLLP: archive the original task and write its `superseded`
/// marker. The author reaches this through the command, or through
/// `decide_task_changes` on an instruction of the author (DCP-FR-IKTU).
///
/// `instruction_line` is the line of DCP-FR-HMUG for a confirmation by tool,
/// and `None` for the command.
pub fn confirm_decomposition_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    task_id: &str,
    by: &Participant,
    instruction_line: Option<&str>,
) -> Result<tasks::TaskRecord, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let guard = task_lock(task_id);
    let outcome = confirm_locked(app, root, store, task_id, by, instruction_line);
    drop(guard);
    match outcome {
        Ok(record) => {
            announce(app, task_id, None, NewTaskChangeCause::Confirmed);
            Ok(record)
        }
        Err(reason) => {
            log_refusal(app, "confirm", task_id, &reason);
            Err(reason)
        }
    }
}

fn confirm_locked<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    task_id: &str,
    by: &Participant,
    instruction_line: Option<&str>,
) -> Result<tasks::TaskRecord, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    require_open_original(app, root, task_id)?;
    // Most recently created first.
    let all = list_impl(root, task_id)?;
    if all.iter().any(|p| p.state == NewTaskState::Pending) {
        return Err(ERR_PROPOSAL_PENDING.into());
    }
    // DCP-FR-FAQQ: oldest first, each with the current name of its task, or
    // the proposed name where that task no longer exists.
    let accepted: Vec<&NewTaskProposal> =
        all.iter().rev().filter(|p| p.state == NewTaskState::Accepted).collect();
    let Some(first) = accepted.first() else {
        return Err(ERR_NOTHING_ACCEPTED.into());
    };
    let names: Vec<tasks::SupersedingTask> = accepted
        .iter()
        .filter_map(|p| {
            let id = p.created_task_id.clone()?;
            let name = tasks::read_task_record(root, &id).map(|r| r.name).unwrap_or(p.name.clone());
            Some(tasks::SupersedingTask { id, name })
        })
        .collect();
    let marker = tasks::SupersededMarker {
        set_id: first.set_id.clone(),
        confirmed_at: now_rfc3339(),
        tasks: names.clone(),
    };
    // The refusal stays typed: an untyped write error can carry a path.
    let record = tasks::mark_task_superseded(root, task_id, marker)
        .map_err(|e| typed_reason(&e).to_string())?;
    tasks::announce_tasks_changed(app, task_id);
    crate::synthesis_store::state::share_task(app, task_id);

    // DCP-FR-QINH: one human comment into the thread of the newest decided
    // proposal. A failed append leaves the confirmation standing.
    if let Some(newest) = all.first() {
        let quoted: Vec<String> = names.iter().map(|d| format!("“{}”", d.name)).collect();
        let mut body =
            format!("Decomposition confirmed. This change is superseded by {}.", quoted.join(", "));
        // DCP-FR-HMUG: a confirmation by tool ends with the instruction line.
        if let Some(line) = instruction_line {
            body.push_str("\n\n");
            body.push_str(line);
        }
        let target = DiscussionTarget::Task { task_id: task_id.to_string() };
        let file_rel = comments::locate_discussion_of(store, &target, &newest.thread_id)
            .and_then(|d| d.fragment_target.map(|f| f.path));
        match comments::add_comment_with_id(
            store,
            thread_ref(task_id, file_rel.as_ref()),
            &newest.thread_id,
            new_note_id(),
            body,
            by,
            &now_rfc3339(),
        ) {
            Ok(thread) => comments::emit_discussion_changed(app, &thread),
            Err(reason) => log_refusal(app, "confirm_comment", task_id, &reason),
        }
    }
    Ok(record)
}
