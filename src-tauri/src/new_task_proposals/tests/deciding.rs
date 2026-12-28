//! Accepting and rejecting a new-task proposal (DCP-FR-KOOA, DCP-FR-AQDM,
//! DCP-FR-FZEP, DCP-FR-PDCP, DCP-FR-EEDK, DCP-FR-GJXE, DCP-FR-KUSI).

use super::*;

// DCP-FR-KOOA / DCP-FR-PDCP / DCP-FR-ZDSP / DRS-FR-EMKG: an acceptance creates
// the task in the original's folder with the body and the sequence, records the
// decision, appends the author's comment, and announces the creation first.
#[test]
fn an_acceptance_creates_the_task_in_the_original_folder() {
    let f = Fixture::new();
    let p = f.record("relay-auth", "The auth part.\n", 1, 3).unwrap();
    f.clear_events();
    let outcome = f.decide(&p.id, NewTaskDecision::Accept, Some("Good split.")).unwrap();
    assert_eq!(outcome.proposal.state, NewTaskState::Accepted);
    let created = outcome.created_task.clone().unwrap();
    assert_eq!(outcome.proposal.created_task_id.as_deref(), Some(created.id.as_str()));
    assert_eq!(created.name, "relay-auth");
    assert_eq!(tasks::task_folder_of(&f.root, &created.id).unwrap(), "UI/Sub");
    assert_eq!(
        created.sequence,
        Some(tasks::TaskSequence {
            set_id: p.set_id.clone(),
            position: 1,
            total: 3,
            original_task_id: f.task_id.clone(),
            original_name: "relay".into(),
        })
    );
    let prompt = tasks::read_task_prompt(&f.root, &created.id).unwrap().content;
    assert_eq!(prompt, "The auth part.\n");
    assert_eq!(outcome.origin_kind, "draft_discussion");
    let last = f.thread().comments.last().unwrap().clone();
    assert_eq!(Some(last.id.clone()), outcome.comment_id);
    assert!(matches!(last.author, Participant::Human { .. }));
    assert!(last.body.starts_with("Accepted the proposed change “relay-auth”, part 1 of 3."));
    assert!(last.body.ends_with("Good split."));
    let causes = f.causes();
    let tasks_at = causes.iter().position(|c| c == "drafts").unwrap();
    let decided_at = causes.iter().position(|c| c == "decided").unwrap();
    assert!(tasks_at < decided_at, "{causes:?}");
    // The original task does not change.
    assert_eq!(
        tasks::read_task_record(&f.root, &f.task_id).unwrap().status,
        tasks::TaskStatus::Active
    );
}

// DCP-FR-FZEP / DCP-FR-PDCP: a rejection creates nothing and keeps the record
// and the body.
#[test]
fn a_rejection_creates_nothing() {
    let f = Fixture::new();
    let p = f.record("a", "body", 1, 2).unwrap();
    let count = tasks::list_tasks_impl(&f.root).tasks.len();
    let outcome = f.decide(&p.id, NewTaskDecision::Reject, None).unwrap();
    assert_eq!(outcome.proposal.state, NewTaskState::Rejected);
    assert!(outcome.created_task.is_none());
    assert_eq!(tasks::list_tasks_impl(&f.root).tasks.len(), count);
    assert_eq!(load_body_impl(&f.root, &p.id).unwrap(), "body");
    let last = f.thread().comments.last().unwrap().clone();
    assert!(last.body.starts_with("Rejected the proposed change “a”, part 1 of 2."));
}

// DCP-FR-EEDK: a proposal is decided once, and an unknown id names nothing.
#[test]
fn a_decided_proposal_and_an_unknown_id_are_refused() {
    let f = Fixture::new();
    let p = f.record("a", "body", 1, 2).unwrap();
    f.decide(&p.id, NewTaskDecision::Reject, None).unwrap();
    let before = f.tree();
    f.clear_events();
    assert_eq!(f.decide(&p.id, NewTaskDecision::Accept, None).unwrap_err(), ERR_ALREADY_DECIDED);
    assert_eq!(
        f.decide("nope", NewTaskDecision::Accept, None).unwrap_err(),
        ERR_PROPOSAL_NOT_FOUND
    );
    assert_eq!(
        f.decide("../x", NewTaskDecision::Reject, None).unwrap_err(),
        ERR_PROPOSAL_NOT_FOUND
    );
    assert_eq!(f.tree(), before);
    assert!(f.causes().is_empty());
}

// DCP-FR-LTEZ: an archived original refuses a decision and creates nothing.
#[test]
fn an_archived_original_refuses_a_decision() {
    let f = Fixture::new();
    let p = f.record("a", "body", 1, 2).unwrap();
    tasks::set_task_status_impl(&f.root, &f.task_id, tasks::TaskStatus::Archived).unwrap();
    let count = tasks::list_tasks_impl(&f.root).tasks.len();
    assert_eq!(f.decide(&p.id, NewTaskDecision::Accept, None).unwrap_err(), ERR_TASK_ARCHIVED);
    assert_eq!(f.decide(&p.id, NewTaskDecision::Reject, None).unwrap_err(), ERR_TASK_ARCHIVED);
    assert_eq!(tasks::list_tasks_impl(&f.root).tasks.len(), count);
}

// DCP-FR-GJXE: a later total and a rejection leave a created task's sequence
// as it is.
#[test]
fn a_created_tasks_sequence_is_never_rewritten() {
    let f = Fixture::new();
    let p = f.record("a", "body", 1, 3).unwrap();
    let created = f.decide(&p.id, NewTaskDecision::Accept, None).unwrap().created_task.unwrap();
    let q = f.record("b", "body", 2, 5).unwrap();
    f.decide(&q.id, NewTaskDecision::Reject, None).unwrap();
    let sequence = tasks::read_task_record(&f.root, &created.id).unwrap().sequence.unwrap();
    assert_eq!((sequence.position, sequence.total), (1, 3));
}

// DCP-FR-KUSI: two acceptances of one proposal create one task.
#[test]
fn two_concurrent_acceptances_create_one_task() {
    let f = Fixture::new();
    let p = f.record("a", "body", 1, 1).unwrap();
    let count = tasks::list_tasks_impl(&f.root).tasks.len();
    let barrier = std::sync::Barrier::new(2);
    let root = &f.root;
    let id = p.id.as_str();
    let results: Vec<Result<NewTaskDecisionOutcome, String>> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let app = f.handle();
                let barrier = &barrier;
                s.spawn(move || {
                    barrier.wait();
                    decide_new_task_in_process(
                        &app,
                        root,
                        root,
                        id,
                        NewTaskDecision::Accept,
                        None,
                        &human(),
                    )
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(tasks::list_tasks_impl(&f.root).tasks.len(), count + 1);
}

// DCP-FR-EJWZ / DCP-FR-PDCP: a decision whose thread is gone still lands, with
// no decision comment.
#[test]
fn a_decision_whose_thread_is_gone_lands_without_a_comment() {
    let f = Fixture::new();
    let p = f.record("a", "body", 1, 1).unwrap();
    let dir = f.new_tasks_dir();
    let mut record: NewTaskProposal = f.root.read_toml(dir.join(format!("{}.toml", p.id))).unwrap();
    record.thread_id = "gone".into();
    f.root.write_toml_atomic(dir.join(format!("{}.toml", p.id)), &record).unwrap();
    let outcome = f.decide(&p.id, NewTaskDecision::Reject, None).unwrap();
    assert_eq!(outcome.proposal.state, NewTaskState::Rejected);
    assert!(outcome.comment_id.is_none());
}

fn set_readonly(path: &std::path::Path, readonly: bool) {
    let mut perms = std::fs::metadata(path).expect("meta").permissions();
    // Reason: the test restores write permission on its own temp directory
    // so that the directory can be deleted; no production code does this.
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(readonly);
    std::fs::set_permissions(path, perms).expect("chmod");
}

// DCP-FR-KOOA: the task is created in the folder that holds the original when
// it is accepted, not when it was proposed.
#[test]
fn an_acceptance_files_the_task_where_the_original_is_now() {
    let f = Fixture::new();
    let p = f.record("a", "body", 1, 2).unwrap();
    tasks::move_task_to_folder_impl(&f.root, &f.task_id, "UI").unwrap();
    let created = f.decide(&p.id, NewTaskDecision::Accept, None).unwrap().created_task.unwrap();
    assert_eq!(tasks::task_folder_of(&f.root, &created.id).unwrap(), "UI");
}

// DCP-FR-AQDM: a task that can not be created changes nothing, and a record
// that can not be written takes the created task back.
#[test]
fn a_failed_acceptance_leaves_nothing_behind() {
    if crate::fs::permission_probe::skip_without_enforcement(
        "a_failed_acceptance_leaves_nothing_behind",
        crate::fs::permission_probe::Injection::Write,
    ) {
        return;
    }
    let f = Fixture::new();
    let p = f.record("a", "body", 1, 2).unwrap();
    let count = tasks::list_tasks_impl(&f.root).tasks.len();
    let folder = f.root.path().join(".synthesis/drafts/UI/Sub");
    set_readonly(&folder, true);
    let refused = f.decide(&p.id, NewTaskDecision::Accept, None);
    set_readonly(&folder, false);
    assert_eq!(refused.unwrap_err(), ERR_WRITE_FAILED);
    assert_eq!(
        f.decide(&p.id, NewTaskDecision::Reject, None).map(|o| o.proposal.state),
        Ok(NewTaskState::Rejected)
    );
    assert_eq!(tasks::list_tasks_impl(&f.root).tasks.len(), count);

    let g = Fixture::new();
    let q = g.record("b", "body", 1, 2).unwrap();
    let count = tasks::list_tasks_impl(&g.root).tasks.len();
    let dir = g.new_tasks_dir();
    set_readonly(&dir, true);
    let refused = g.decide(&q.id, NewTaskDecision::Accept, None);
    set_readonly(&dir, false);
    assert_eq!(refused.unwrap_err(), ERR_WRITE_FAILED);
    assert_eq!(tasks::list_tasks_impl(&g.root).tasks.len(), count, "the created task is gone");
    assert_eq!(list_impl(&g.root, &g.task_id).unwrap()[0].state, NewTaskState::Pending);
}

// DCP-FR-GDTC / DCP-FR-ZJRW: an update whose comment can not be appended
// restores both files to the bytes they held.
#[test]
fn an_update_whose_comment_fails_restores_both_files() {
    let f = Fixture::new();
    f.record("a", "body", 1, 2).unwrap();
    comments::set_resolution_to(
        &f.root,
        ThreadRef::discussion(&f.task_id),
        &f.thread_id,
        true,
        &human(),
        "2026-01-02T00:00:00Z",
    )
    .unwrap();
    let before = f.tree();
    let change = NewTaskUpdate::Change {
        name: Some("b".into()),
        body: Some("other body".into()),
        position: None,
        total: None,
    };
    assert_eq!(f.update(change), Err(ERR_DISCUSSION_RESOLVED.into()));
    let after: Vec<_> =
        f.tree().into_iter().filter(|(p, _)| p.starts_with(f.new_tasks_dir())).collect();
    let was: Vec<_> =
        before.into_iter().filter(|(p, _)| p.starts_with(f.new_tasks_dir())).collect();
    assert_eq!(after, was);
}

/// Propose and accept one part of the task, in a discussion of its own.
fn accept_part(
    app: &tauri::AppHandle<tauri::test::MockRuntime>,
    root: &fs::RootFs,
    task_id: &str,
    name: &str,
    position: i64,
) -> String {
    let target = DiscussionTarget::Task { task_id: task_id.to_string() };
    let stamp = comments::Stamp { by: &human(), at: "2026-01-01T00:00:00Z" };
    let body = "@arch split it".to_string();
    let thread =
        comments::open_discussion_in(root, root, &target, None, body, Vec::new(), stamp).unwrap();
    let input = NewTaskInput {
        task_id,
        name,
        body: "Part.\n",
        position,
        total: 2,
        rationale: "<spoken>A part.</spoken>",
        agent: &agent(),
        target: ThreadRef::discussion(task_id),
        thread_id: &thread.id,
    };
    let made = record_new_task_proposal(app, root, root, input).unwrap();
    let accept = NewTaskDecision::Accept;
    decide_new_task_in_process(app, root, root, &made.id, accept, None, &human())
        .unwrap()
        .created_task
        .unwrap()
        .id
}

/// DCP-FR-TZPN, FOR-FR-HJIP: a part of an unpublished task is one too,
/// after the accepted part before it.
#[test]
fn a_part_of_a_task_stays_with_the_feature() {
    use crate::factory::orchestrator::effects::LiveEffects;
    use crate::factory::orchestrator::ops_publish::record_unpublished_task;
    use crate::factory::orchestrator::store::{home, load};
    let h = crate::factory::orchestrator::tests_fake::flow_harness();
    let (app, root) = (h.handle(), h.root());
    let task_id = tasks::create_task_impl(&root, Some("Big"), None).unwrap().task.id;
    record_unpublished_task(&app, &crate::logging::BUFFER, &LiveEffects, "f1", &task_id).unwrap();
    let accept = |name: &str, position: i64| accept_part(&app, &root, &task_id, name, position);
    let (one, two) = (accept("One", 1), accept("Two", 2));
    let stored = load(&home(&app).unwrap()).unwrap().unpublished;
    let of = |id: &str| stored.iter().find(|u| u.task_id == id).unwrap();
    assert_eq!((of(&one).feature_id.as_str(), of(&one).after.len()), ("f1", 0));
    assert_eq!((of(&two).feature_id.as_str(), &of(&two).after), ("f1", &vec![one]));
}

/// DCP-FR-TZPN: a feature that left the plan refuses the task, and the
/// acceptance and its task stay.
#[test]
fn a_part_of_a_feature_that_is_gone_stays_a_task() {
    use crate::factory::orchestrator::store::{home, load, update, UnpublishedTask};
    let h = crate::factory::orchestrator::tests_fake::flow_harness();
    let (app, root) = (h.handle(), h.root());
    let task_id = tasks::create_task_impl(&root, Some("Big"), None).unwrap().task.id;
    update(&home(&app).unwrap(), |state| {
        state.unpublished.push(UnpublishedTask::new("f-gone", &task_id));
        Ok(())
    })
    .unwrap();
    let created = accept_part(&app, &root, &task_id, "One", 1);
    assert!(tasks::task_record(&root, &created).is_ok());
    assert_eq!(load(&home(&app).unwrap()).unwrap().unpublished.len(), 1);
}
