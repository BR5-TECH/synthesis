//! Tests for the decomposition in `discussion_history`
//! (`AGC-agent-conversations.md` AGC-FR-TIGM, AGC-FR-ZZWP).

use tempfile::TempDir;

use super::*;
use crate::comments::{Participant, Stamp, ThreadRef};
use crate::new_task_proposals as nd;

fn human() -> Participant {
    Participant::Human {
        login: "raver119".into(),
        display_name: None,
        email: None,
        account_id: None,
    }
}

fn agent() -> Participant {
    Participant::Agent { agent_id: "a".into(), handle: "arch".into(), model: None, title: None }
}

struct Task {
    _dir: TempDir,
    root: crate::fs::RootFs,
    task_id: String,
    thread_id: String,
}

impl Task {
    fn new() -> Task {
        let dir = TempDir::new().expect("tempdir");
        let root = crate::fs::RootFs::for_root(crate::changes::canonicalize_lenient(dir.path()));
        let task_id = crate::tasks::create_task_at_root(&root, Some("relay")).unwrap().task.id;
        let thread = crate::comments::open_discussion_in(
            &root,
            &root,
            &DiscussionTarget::Task { task_id: task_id.clone() },
            None,
            "@arch decompose it".into(),
            Vec::new(),
            Stamp { by: &human(), at: "2026-01-01T00:00:00Z" },
        )
        .unwrap();
        Task { _dir: dir, root, task_id, thread_id: thread.id }
    }

    fn roots(&self) -> Roots<'_> {
        Roots::new(&self.root, &self.root)
    }

    fn propose(&self, name: &str, body: &str, position: i64) -> nd::NewTaskProposal {
        nd::record_new_task_proposal(
            &crate::tools::tests::mock_app().handle().clone(),
            &self.root,
            &self.root,
            nd::NewTaskInput {
                task_id: &self.task_id,
                name,
                body,
                position,
                total: 3,
                rationale: "<spoken>Next part.</spoken>",
                agent: &agent(),
                target: ThreadRef::discussion(&self.task_id),
                thread_id: &self.thread_id,
            },
        )
        .unwrap()
    }

    fn reject(&self, id: &str) {
        nd::decide_new_task_in_process(
            &crate::tools::tests::mock_app().handle().clone(),
            &self.root,
            &self.root,
            id,
            nd::NewTaskDecision::Reject,
            None,
            &human(),
        )
        .unwrap();
    }

    fn thread(&self) -> comments::Discussion {
        comments::locate_discussion_of(
            &self.root,
            &DiscussionTarget::Task { task_id: self.task_id.clone() },
            &self.thread_id,
        )
        .unwrap()
    }
}

// AGC-FR-TIGM: the history ends with the decomposition, its id, and whether it
// is confirmed, then every proposal oldest first, and the body of the pending
// proposal alone.
#[test]
fn the_history_ends_with_the_decomposition_and_the_pending_body() {
    let d = Task::new();
    let first = d.propose("relay-auth", "FIRST-BODY", 1);
    d.reject(&first.id);
    let second = d.propose("relay-sync", "SECOND-BODY", 2);
    let body = discussion_state_text(d.roots(), &d.thread(), "");
    let named = format!("The decomposition {} of this task, not confirmed,", first.set_id);
    let at = body.find(&named).expect("the decomposition, by its id");
    let tail = &body[at..];
    let one = tail.find(&first.id).unwrap();
    let two = tail.find(&second.id).unwrap();
    assert!(one < two, "oldest first");
    assert!(tail.contains("part 1 of 3 — “relay-auth” — rejected"));
    assert!(tail.contains("part 2 of 3 — “relay-sync” — pending"));
    assert!(tail.contains("SECOND-BODY"));
    assert!(!body.contains("FIRST-BODY"));
}

// AGC-FR-TIGM: a confirmed decomposition says so.
#[test]
fn a_confirmed_decomposition_says_it_is_confirmed() {
    let d = Task::new();
    let first = d.propose("relay-auth", "FIRST-BODY", 1);
    let marker = crate::tasks::SupersededMarker {
        set_id: first.set_id.clone(),
        confirmed_at: "2026-01-01T00:00:00Z".into(),
        tasks: Vec::new(),
    };
    crate::tasks::mark_task_superseded(d.roots().worktree, &d.task_id, marker).expect("marked");
    let text = decomposition_text(d.roots(), &d.thread().target).expect("decomposition");
    assert!(text.contains(&format!("The decomposition {} of this task, confirmed,", first.set_id)));
}

// AGC-FR-TIGM: a task with no new-task proposal, and a note, have none.
#[test]
fn a_target_with_no_new_task_proposal_has_no_decomposition() {
    let d = Task::new();
    assert!(decomposition_text(d.roots(), &d.thread().target).is_none());
    let note = DiscussionTarget::Note { note_id: "n".into() };
    assert!(decomposition_text(d.roots(), &note).is_none());
}

// AGC-FR-ZZWP: a reference names the proposal as it stands and never its body.
#[test]
fn a_reference_names_the_proposal_as_it_stands() {
    let d = Task::new();
    let p = d.propose("relay-auth", "ZEBRA-BODY", 1);
    let reads = new_task_reads(d.roots(), &d.thread());
    let line = new_task_line(
        &comments::Attachment::NewTaskProposal {
            proposal_id: p.id.clone(),
            task_id: d.task_id.clone(),
            update: None,
        },
        &reads,
    );
    assert!(line.starts_with("[proposed a new task: id "), "{line}");
    assert!(line.contains("part 1 of 3 — “relay-auth” — pending"));
    assert!(!line.contains("ZEBRA-BODY"));
    let changed = new_task_line(
        &comments::Attachment::NewTaskProposal {
            proposal_id: p.id.clone(),
            task_id: d.task_id.clone(),
            update: Some(comments::NewTaskUpdateAction::Withdraw),
        },
        &reads,
    );
    assert!(changed.starts_with("[withdrew the proposed new task"));
    let subject = new_task_line(
        &comments::Attachment::NewTaskSubject {
            proposal_id: p.id.clone(),
            task_id: d.task_id.clone(),
        },
        &reads,
    );
    assert!(subject.starts_with("[about the proposed new task: id "));
    let unknown = new_task_line(
        &comments::Attachment::NewTaskSubject {
            proposal_id: "gone".into(),
            task_id: d.task_id.clone(),
        },
        &reads,
    );
    assert_eq!(unknown, "[about the proposed new task gone]");
}

// AGC-FR-MATQ, AGC-FR-TIGM: a bounded pending body keeps its start and ends
// with the partial line; at its own size it is whole.
#[test]
fn a_bounded_pending_body_keeps_its_start() {
    let d = Task::new();
    let body = format!("BODY-START{}BODY-END", "b".repeat(100));
    d.propose("relay-auth", &body, 1);
    let target = d.thread().target;
    let whole = decomposition_text_within(d.roots(), &target, usize::MAX).unwrap();
    assert_eq!(whole.body_chars, body.chars().count());
    assert!(whole.text.contains("BODY-END"));
    let same = decomposition_text_within(d.roots(), &target, whole.body_chars).unwrap();
    assert_eq!(same.text, whole.text);

    let cut = decomposition_text_within(d.roots(), &target, 10).unwrap();
    assert!(cut.text.contains(&format!("BODY-START\n{TASK_BODY_PARTIAL_LINE}")));
    assert!(!cut.text.contains("BODY-END"));
    let none = decomposition_text_within(d.roots(), &target, 0).unwrap();
    assert!(none.text.contains(&format!("Its body:\n\n{TASK_BODY_PARTIAL_LINE}")));
}

// AGC-FR-YQVB, AGC-FR-MATQ: a tail above half of the bound cuts the pending
// body first, and the tail then fits half.
#[test]
fn a_large_tail_cuts_the_pending_body_first() {
    let d = Task::new();
    d.propose("relay-auth", &format!("BODY-START{}BODY-END", "b".repeat(60_000)), 1);
    let thread = d.thread();
    let (tail, cut) = history_tail(d.roots(), &thread, None, 40_000);
    assert!(cut);
    assert!(tail.chars().count() <= 20_000, "{}", tail.chars().count());
    assert!(tail.contains("BODY-START"));
    assert!(tail.contains(TASK_BODY_PARTIAL_LINE));
    assert!(!tail.contains("BODY-END"));

    // Within half, the tail is whole and nothing is cut.
    let (whole, cut) = history_tail(d.roots(), &thread, None, 1_000_000);
    assert!(!cut);
    assert!(whole.contains("BODY-END"));
}

// AGC-FR-MATQ, AGC-FR-QSWD: the question set is never cut, also when it alone
// is above half of the bound.
#[test]
fn the_question_set_is_never_cut() {
    let d = Task::new();
    let thread = d.thread();
    let questions = format!("QUESTIONS{}END", "q".repeat(5_000));
    let (tail, cut) = history_tail(d.roots(), &thread, Some(questions.clone()), 2_000);
    assert!(!cut);
    assert!(tail.ends_with(&questions));
}
