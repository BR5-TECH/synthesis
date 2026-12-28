//! Confirming a decomposition (DCP-FR-VLLP, DCP-FR-FAQQ, DCP-FR-ORTA,
//! DCP-FR-QINH, DCP-FR-HMUG, DRS-FR-NAZG).

use super::*;

// DCP-FR-VLLP / DCP-FR-FAQQ / DCP-FR-QINH: the confirmation archives the
// original, names the accepted tasks oldest first with their current names,
// appends one comment, and announces the marker before its own event.
#[test]
fn a_confirmation_archives_the_original_and_names_the_accepted_tasks() {
    let f = Fixture::new();
    let one = f.record("relay-auth", "a", 1, 3).unwrap();
    let first = f.decide(&one.id, NewTaskDecision::Accept, None).unwrap().created_task.unwrap();
    let two = f.record("relay-mid", "b", 2, 3).unwrap();
    f.decide(&two.id, NewTaskDecision::Reject, None).unwrap();
    let three = f.record("relay-sync", "c", 3, 3).unwrap();
    let third = f.decide(&three.id, NewTaskDecision::Accept, None).unwrap().created_task.unwrap();
    tasks::rename_task_impl(&f.root, &first.id, "relay-auth-v2").unwrap();
    tasks::delete_task_impl(&f.root, &f.root, &third.id).unwrap();
    let prompt_before = tasks::read_task_prompt(&f.root, &f.task_id).unwrap().content;
    f.clear_events();

    let record = f.confirm().unwrap();
    assert_eq!(record.status, tasks::TaskStatus::Archived);
    let marker = record.superseded.unwrap();
    assert_eq!(marker.set_id, one.set_id);
    assert_eq!(
        marker.tasks,
        vec![
            tasks::SupersedingTask { id: first.id, name: "relay-auth-v2".into() },
            tasks::SupersedingTask { id: third.id, name: "relay-sync".into() },
        ]
    );
    // DCP-FR-FAQQ: the prompt is untouched and the task is kept.
    assert_eq!(tasks::read_task_prompt(&f.root, &f.task_id).unwrap().content, prompt_before);
    let last = f.thread().comments.last().unwrap().clone();
    assert!(last.body.starts_with("Decomposition confirmed."));
    // DCP-FR-HMUG: a confirmation from the command appends no instruction line.
    assert!(!last.body.contains("Decided by"));
    assert!(!last.body.contains("\n\n"));
    assert!(matches!(last.author, Participant::Human { .. }));
    assert_eq!(f.causes(), vec!["drafts", "confirmed"]);
}

// DCP-FR-VLLP: a pending proposal, and no accepted one, each refuse.
#[test]
fn a_confirmation_needs_no_pending_and_one_accepted_proposal() {
    let f = Fixture::new();
    assert_eq!(f.confirm().unwrap_err(), ERR_NOTHING_ACCEPTED);
    let p = f.record("a", "body", 1, 2).unwrap();
    assert_eq!(f.confirm().unwrap_err(), ERR_PROPOSAL_PENDING);
    f.decide(&p.id, NewTaskDecision::Reject, None).unwrap();
    f.record("b", "body", 2, 2).unwrap();
    f.update(NewTaskUpdate::Withdraw).unwrap();
    assert_eq!(f.confirm().unwrap_err(), ERR_NOTHING_ACCEPTED);
    let status = tasks::read_task_record(&f.root, &f.task_id).unwrap().status;
    assert_eq!(status, tasks::TaskStatus::Active);
}

// DCP-FR-ORTA / DRS-FR-NAZG: after a confirmation the decomposition is closed,
// also when the original is restored.
#[test]
fn a_confirmed_decomposition_stays_closed_after_a_restore() {
    let f = Fixture::new();
    let p = f.record("a", "body", 1, 1).unwrap();
    f.decide(&p.id, NewTaskDecision::Accept, None).unwrap();
    f.confirm().unwrap();
    assert_eq!(f.confirm().unwrap_err(), ERR_DECOMPOSITION_CONFIRMED);
    let restored =
        tasks::set_task_status_impl(&f.root, &f.task_id, tasks::TaskStatus::Active).unwrap();
    assert!(restored.superseded.is_some());
    assert_eq!(f.record("b", "body", 1, 1).unwrap_err(), ERR_DECOMPOSITION_CONFIRMED);
    assert_eq!(f.confirm().unwrap_err(), ERR_DECOMPOSITION_CONFIRMED);
}

// DCP-FR-ORTA: a pending proposal of a superseded task can not be accepted.
#[test]
fn a_pending_proposal_of_a_superseded_task_is_not_decided() {
    let f = Fixture::new();
    let p = f.record("a", "body", 1, 1).unwrap();
    tasks::mark_task_superseded(
        &f.root,
        &f.task_id,
        tasks::SupersededMarker {
            set_id: p.set_id.clone(),
            confirmed_at: "t".into(),
            tasks: vec![],
        },
    )
    .unwrap();
    tasks::set_task_status_impl(&f.root, &f.task_id, tasks::TaskStatus::Active).unwrap();
    let count = tasks::list_tasks_impl(&f.root).tasks.len();
    assert_eq!(
        f.decide(&p.id, NewTaskDecision::Accept, None).unwrap_err(),
        ERR_DECOMPOSITION_CONFIRMED
    );
    assert_eq!(tasks::list_tasks_impl(&f.root).tasks.len(), count);
}

// DCP-FR-LMJW: no new-task operation contributes a statistics line, and no
// timer decides a proposal. Checked over the module's own sources.
#[test]
fn no_new_task_operation_writes_a_statistics_line_or_holds_a_timer() {
    let sources = [
        include_str!("../../new_task_proposals.rs"),
        include_str!("../recording.rs"),
        include_str!("../deciding.rs"),
        include_str!("../confirming.rs"),
        include_str!("../commands.rs"),
    ];
    for source in sources {
        assert!(!source.contains("statistics::"), "a statistics call");
        assert!(!source.contains("tokio::time") && !source.contains("thread::sleep"), "a timer");
    }
}

// SBY-FR-XOMT: an accepted new task is shared, and a confirmed decomposition
// shares the task that it supersedes.
#[test]
fn an_accepted_task_and_a_superseded_task_are_shared() {
    let f = Fixture::new();
    let shares = crate::synthesis_store::tests::ShareLog::install(&f.handle());
    let p = f.record("relay-auth", "The auth part.\n", 1, 1).unwrap();
    assert!(shares.take().is_empty());

    let created = f.decide(&p.id, NewTaskDecision::Accept, None).unwrap().created_task.unwrap();
    assert_eq!(shares.take(), [created.id]);

    f.confirm().unwrap();
    assert_eq!(shares.take(), [f.task_id.as_str()]);
}
