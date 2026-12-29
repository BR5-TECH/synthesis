//! Tests for `PND-propose-new-task-tool.md`.

use rig::tool::{PortableTool, ToolErrorKind};
use tempfile::TempDir;

use super::*;
use crate::comments::{DiscussionTarget, Participant};
use crate::logging::{Domain, LogBuffer, LogFilter, LogLevel};
use crate::tools::tests::{block_on, closed_project, mounted};

const RATIONALE: &str = "The auth part ships alone. <spoken>Auth first.</spoken>";

fn human() -> Participant {
    Participant::Human {
        login: "raver119".into(),
        display_name: None,
        email: None,
        account_id: None,
    }
}

fn agent() -> Participant {
    Participant::Agent {
        agent_id: "agent-1".into(),
        handle: "arch".into(),
        model: Some("m".into()),
        title: Some("Developer".into()),
    }
}

struct Fixture {
    open: crate::tools::tests::Fixture,
    path: std::path::PathBuf,
    task_id: String,
    thread_id: String,
    proposed: Arc<AtomicBool>,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = TempDir::new().expect("tempdir");
        let path = crate::changes::canonicalize_lenient(dir.path());
        let root = crate::fs::RootFs::for_root(&path);
        let created = crate::tasks::create_task_at_root(&root, Some("relay")).expect("draft");
        let thread = crate::comments::open_discussion_in(
            &root,
            &root,
            &DiscussionTarget::Task { task_id: created.task.id.clone() },
            None,
            "@arch decompose it".into(),
            Vec::new(),
            crate::comments::Stamp { by: &human(), at: "2026-01-01T00:00:00Z" },
        )
        .expect("discussion");
        Fixture {
            open: mounted(dir),
            path,
            task_id: created.task.id,
            thread_id: thread.id,
            proposed: Arc::new(AtomicBool::new(false)),
        }
    }

    fn root(&self) -> crate::fs::RootFs {
        crate::fs::RootFs::for_root(&self.path)
    }

    fn tool_for(&self, origin: ConversationOrigin) -> ProposeNewTaskTool<tauri::test::MockRuntime> {
        ProposeNewTaskTool::new(
            self.open.handle(),
            crate::agent_conversations::OwnedRoots::new(self.root(), self.root()),
            origin,
            agent(),
            Arc::clone(&self.proposed),
        )
    }

    fn tool(&self) -> ProposeNewTaskTool<tauri::test::MockRuntime> {
        self.tool_for(ConversationOrigin::stub_task(
            self.thread_id.clone(),
            self.task_id.clone(),
            false,
        ))
    }

    fn call(&self, args: serde_json::Value) -> Result<ProposeNewTaskOutput, ToolRefusal> {
        block_on(self.tool().call(serde_json::from_value(args).expect("args")))
    }

    fn comments(&self) -> usize {
        crate::comments::fold_discussion(&self.root(), &self.task_id)
            .into_iter()
            .find(|t| t.id == self.thread_id)
            .map(|t| t.comments.len())
            .unwrap_or(0)
    }

    fn proposals(&self) -> Vec<nd::NewTaskProposal> {
        nd::list_impl(&self.root(), &self.task_id).unwrap()
    }
}

fn new_draft(name: &str, position: i64, total: i64) -> serde_json::Value {
    serde_json::json!({
        "rationale": RATIONALE,
        "name": name,
        "body": "# Part\n\nThe part.\n",
        "position": position,
        "total": total,
    })
}

fn records(buffer: &LogBuffer, domain: Domain) -> Vec<crate::logging::LogRecord> {
    buffer
        .query(
            &LogFilter {
                min_level: LogLevel::Debug,
                domains: vec![domain],
                ..LogFilter::default()
            },
            None,
            1000,
        )
        .expect("the buffer answers")
        .records
}

// PND-FR-UXPK / PND-FR-XJHL / PND-FR-JNGE: a portable tool with the fixed
// description and a schema that names no task, folder, or path.
#[test]
fn it_is_a_portable_tool_with_the_fixed_description() {
    let f = Fixture::new();
    let tool = f.tool();
    assert_eq!(
        <ProposeNewTaskTool<tauri::test::MockRuntime> as PortableTool>::NAME,
        "propose_new_task"
    );
    assert_eq!(tool.description(), DESCRIPTION);
    let schema = tool.parameters();
    let mut keys: Vec<_> = schema["properties"].as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, vec!["body", "name", "position", "rationale", "total", "update"]);
    assert_eq!(schema["required"], serde_json::json!(["rationale"]));
}

// PND-FR-INGY / PND-FR-KGRN / PND-FR-LKHU / PND-FR-HXUB / PND-FR-VHYX: a call
// records one proposal and one comment by the agent, sets the flag, and
// returns the data object.
#[test]
fn a_call_records_one_proposal_and_one_comment_and_ends_the_turn() {
    let f = Fixture::new();
    let before = f.comments();
    let out = f.call(new_draft("relay-auth", 1, 3)).expect("proposed");
    assert_eq!(out, ProposeNewTaskOutput { proposed: true });
    assert!(f.proposed.load(Ordering::SeqCst));
    assert_eq!(f.comments(), before + 1);
    let all = f.proposals();
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].name.as_str(), all[0].position, all[0].total), ("relay-auth", 1, 3));
    assert_eq!(all[0].agent, agent());
    assert_eq!(all[0].rationale, RATIONALE);
}

// PND-FR-UQCD: the original task and its prompt are unchanged and no task is
// created.
#[test]
fn a_call_changes_nothing_of_the_original_and_creates_no_task() {
    let f = Fixture::new();
    let root = f.root();
    let record = crate::tasks::read_task_record(&root, &f.task_id).unwrap();
    let prompt = crate::tasks::read_task_prompt(&root, &f.task_id).unwrap().content;
    f.call(new_draft("a", 1, 2)).unwrap();
    assert_eq!(crate::tasks::read_task_record(&root, &f.task_id).unwrap(), record);
    assert_eq!(crate::tasks::read_task_prompt(&root, &f.task_id).unwrap().content, prompt);
    assert_eq!(crate::tasks::list_tasks_impl(&root).tasks.len(), 1);
}

// PND-FR-YFES: with no open project the call is the shared refusal.
#[test]
fn a_call_with_no_open_project_is_refused() {
    let f = Fixture::new();
    let closed = closed_project();
    let tool = ProposeNewTaskTool::new(
        closed.handle().clone(),
        crate::agent_conversations::OwnedRoots::new(f.root(), f.root()),
        ConversationOrigin::stub_task("t", "d", false),
        agent(),
        Arc::new(AtomicBool::new(false)),
    );
    let refused =
        block_on(tool.call(serde_json::from_value(new_draft("a", 1, 1)).unwrap())).unwrap_err();
    assert_eq!(refused, ToolRefusal::NoProjectOpen);
}

// PND-FR-YFES, CVL-FR-HDQY: every conversation is offered the tool, so a call
// on a target that is not a task refuses with the refusal of a conversation
// that is not about a task. It is a refusal the model cannot retry, and it
// leaves no proposal and sets no flag.
#[test]
fn a_call_on_every_target_but_a_task_is_refused_as_not_a_task() {
    let f = Fixture::new();
    let factory = crate::comments::open_discussion_unchecked(
        &f.root(),
        &DiscussionTarget::Factory {
            surface: crate::comments::FactorySurface::Roadmap,
            subject: None,
        },
        None,
        "@arch what waits?".into(),
        Vec::new(),
        &human(),
        "2026-01-01T00:00:00Z",
    )
    .expect("a Factory discussion");
    let origins = [
        ("an artifact", ConversationOrigin::stub_artifact("t", "spec.md", false)),
        ("a note", ConversationOrigin::stub_note("t", "n1")),
        ("the Map", ConversationOrigin::stub_map("t")),
        ("a document", ConversationOrigin::stub_document("t", "doc-1", false)),
        ("a Factory surface", ConversationOrigin::of(&factory)),
    ];
    let before = f.comments();
    for (what, origin) in origins {
        let refused = block_on(
            f.tool_for(origin).call(serde_json::from_value(new_draft("a", 1, 1)).unwrap()),
        )
        .unwrap_err();
        assert_eq!(refused.kind(), ToolErrorKind::PermissionDenied, "{what}");
        assert!(!refused.retryable(), "{what}");
        assert_eq!(refused.to_string(), NOT_A_TASK, "{what}");
    }
    assert!(!f.proposed.load(Ordering::SeqCst), "a refusal ends no turn");
    assert_eq!(f.comments(), before, "a refusal posts nothing");
}

// PND-FR-AUFP / PND-FR-AFEX / PND-FR-DDUJ: the argument refusals, each
// retryable, and nothing recorded.
#[test]
fn the_argument_refusals_record_nothing() {
    let f = Fixture::new();
    let cases = [
        (
            serde_json::json!({"rationale": RATIONALE, "name": " ", "body": "b", "position": 1, "total": 1}),
            BLANK_NAME,
        ),
        (
            serde_json::json!({"rationale": RATIONALE, "name": "n", "body": "", "position": 1, "total": 1}),
            BLANK_BODY,
        ),
        (
            serde_json::json!({"rationale": RATIONALE, "name": "n", "body": "b", "position": 0, "total": 1}),
            BAD_POSITION,
        ),
        (
            serde_json::json!({"rationale": RATIONALE, "name": "n", "body": "b", "position": 3, "total": 2}),
            BAD_POSITION,
        ),
        (serde_json::json!({"rationale": RATIONALE, "name": "n", "body": "b"}), BAD_POSITION),
        (
            serde_json::json!({"rationale": "  ", "name": "n", "body": "b", "position": 1, "total": 1}),
            BLANK_RATIONALE,
        ),
        (
            serde_json::json!({"rationale": "no tag", "name": "n", "body": "b", "position": 1, "total": 1}),
            RATIONALE_NO_SPOKEN_PART,
        ),
        (
            serde_json::json!({"rationale": "no tag", "update": {"action": "withdraw"}}),
            RATIONALE_NO_SPOKEN_PART,
        ),
    ];
    for (args, message) in cases {
        let refused = f.call(args).unwrap_err();
        assert_eq!(refused, ToolRefusal::InvalidArguments(message));
        assert_eq!(refused.kind(), ToolErrorKind::InvalidArgs);
        assert!(refused.retryable());
    }
    assert!(f.proposals().is_empty());
    assert!(!f.proposed.load(Ordering::SeqCst));
}

// PND-FR-VPXH: the prompt of a new proposal and of an update holds no broken
// diagram. A refused call records and changes nothing.
#[test]
fn a_prompt_with_a_broken_diagram_is_refused() {
    let f = Fixture::new();
    let body = "# Part\n\n```mermaid\nsequenceDiagram\n  A->>: hi ->>\n```\n";
    let broken = |mut args: serde_json::Value| {
        args["body"] = serde_json::json!(body);
        let refused = f.call(args).unwrap_err();
        assert_eq!(refused.reason(), "broken_diagram");
        assert_eq!(refused.kind(), ToolErrorKind::InvalidArgs);
        assert!(refused.retryable());
        let text = refused.to_string();
        let start = "A diagram in the new task does not draw.\n- Diagram 1 of 1 (`mermaid`, ";
        assert!(text.starts_with(start), "{text}");
    };
    broken(new_draft("a", 1, 2));
    assert!(f.proposals().is_empty());
    assert!(!f.proposed.load(Ordering::SeqCst));

    f.call(new_draft("a", 1, 2)).unwrap();
    let (before, comments) = (f.proposals(), f.comments());
    broken(serde_json::json!({ "rationale": RATIONALE, "update": { "action": "change" } }));
    assert_eq!((f.proposals(), f.comments()), (before, comments));
}

// PND-FR-AFEX: an earlier proposal at the same position refuses no call.
#[test]
fn the_same_position_can_be_proposed_again_after_a_rejection() {
    let f = Fixture::new();
    f.call(new_draft("a", 2, 3)).unwrap();
    let id = f.proposals()[0].id.clone();
    nd::decide_new_task_in_process(
        &f.open.handle(),
        &f.root(),
        &f.root(),
        &id,
        nd::NewTaskDecision::Reject,
        None,
        &human(),
    )
    .unwrap();
    assert!(f.call(new_draft("a2", 2, 3)).is_ok());
}

// PND-FR-BGJI: a second proposal while one is open is the retryable
// PermissionDenied refusal.
#[test]
fn a_proposal_while_one_is_open_is_refused_and_retryable() {
    let f = Fixture::new();
    f.call(new_draft("a", 1, 2)).unwrap();
    let refused = f.call(new_draft("b", 2, 2)).unwrap_err();
    assert_eq!(refused.kind(), ToolErrorKind::PermissionDenied);
    assert!(refused.retryable());
    assert_eq!(refused.to_string(), PROPOSAL_OPEN);
    assert_eq!(f.proposals().len(), 1);
}

// PND-FR-GPNN / PND-FR-BVNO: a closed task and a resolved conversation are
// not retryable, each with its own message.
#[test]
fn a_closed_task_and_a_resolved_conversation_are_not_retryable() {
    let f = Fixture::new();
    crate::tasks::set_task_status_impl(&f.root(), &f.task_id, crate::tasks::TaskStatus::Archived)
        .unwrap();
    let refused = f.call(new_draft("a", 1, 1)).unwrap_err();
    assert_eq!(refused.to_string(), TASK_ARCHIVED);
    assert!(!refused.retryable());
    assert_eq!(refused.kind(), ToolErrorKind::PermissionDenied);

    let g = Fixture::new();
    crate::comments::set_resolution_to(
        &g.root(),
        crate::comments::ThreadRef::discussion(&g.task_id),
        &g.thread_id,
        true,
        &human(),
        "2026-01-02T00:00:00Z",
    )
    .unwrap();
    let refused = g.call(new_draft("a", 1, 1)).unwrap_err();
    assert_eq!(refused.to_string(), CONVERSATION_RESOLVED);
    assert!(!refused.retryable());
}

// PND-FR-GPNN: every closed state maps to its own fixed refusal.
#[test]
fn every_closed_state_maps_to_its_own_refusal() {
    for (error, message) in [
        (nd::ERR_TASK_ARCHIVED, TASK_ARCHIVED),
        (nd::ERR_TASK_GRADUATED, TASK_GRADUATED),
        (nd::ERR_TASK_LOCKED, TASK_LOCKED),
        (nd::ERR_TASK_GITHUB_SHADOW, TASK_GITHUB_ISSUE),
        (nd::ERR_DECOMPOSITION_CONFIRMED, DECOMPOSITION_CONFIRMED),
    ] {
        let refusal = refusal_for(error);
        assert_eq!(refusal.to_string(), message);
        assert_eq!(refusal.kind(), ToolErrorKind::PermissionDenied);
        assert!(!refusal.retryable());
    }
    // PND-FR-SQTD: a write that failed is the retryable `Other`.
    let failed = refusal_for(nd::ERR_WRITE_FAILED);
    assert_eq!(failed.kind(), ToolErrorKind::Other);
    assert!(failed.retryable());
    assert_eq!(failed.to_string(), NOT_RECORDED);
}

/// Record a change proposal of the task, as `propose_task_changes` does.
fn record_a_change(f: &Fixture) {
    let root = f.root();
    let path = crate::tasks::read_task_record(&root, &f.task_id).unwrap().prompt_path.unwrap();
    crate::tasks::save_task_file_impl(&root, &f.task_id, &path, "Loose notes.\n").unwrap();
    crate::task_proposals::record_proposal(
        &f.open.handle(),
        &root,
        &root,
        crate::task_proposals::NewProposal {
            task_id: &f.task_id,
            path: &path,
            hunks: &[crate::task_proposals::hunks::ProposedHunk {
                kind: crate::task_proposals::anchors::HunkKind::Replace,
                before: Some("Loose notes.".into()),
                after: Some("Tight notes.".into()),
                after_text: None,
                lead: None,
                trail: None,
                note: None,
                title: None,
                diagram: false,
                diagram_form: crate::text_hunks::hunks::DiagramForm::default(),
            }],
            rationale: RATIONALE,
            agent: &agent(),
            target: crate::comments::ThreadRef::discussion(&f.task_id),
            thread_id: &f.thread_id,
        },
    )
    .expect("a change proposal");
}

// PND-FR-XGNE / PDC-FR-WEWV: an open change proposal refuses no call of this
// tool, and an open new-task proposal does not take the pending slot of
// `propose_task_changes`.
#[test]
fn a_change_proposal_and_a_new_task_can_be_open_together() {
    for change_first in [true, false] {
        let f = Fixture::new();
        if change_first {
            record_a_change(&f);
        }
        f.call(new_draft("a", 1, 2))
            .unwrap_or_else(|refusal| panic!("change first {change_first}: {refusal}"));
        if !change_first {
            record_a_change(&f);
        }
    }
}

// PND-FR-APJP / PND-FR-HVWR / PND-FR-WQJQ / PND-FR-VHYX / PDC-FR-DTNJ: a change
// replaces the
// fields given and a withdraw takes the proposal back, each with one comment.
#[test]
fn an_update_changes_or_withdraws_the_open_proposal() {
    let f = Fixture::new();
    f.call(new_draft("a", 1, 2)).unwrap();
    let before = f.comments();
    f.call(serde_json::json!({"rationale": RATIONALE, "update": {"action": "change"}, "total": 4}))
        .unwrap();
    let p = &f.proposals()[0];
    assert_eq!((p.name.as_str(), p.total, p.revision), ("a", 4, 2));
    assert_eq!(f.comments(), before + 1);
    f.call(serde_json::json!({"rationale": RATIONALE, "update": {"action": "withdraw"}})).unwrap();
    assert_eq!(f.proposals()[0].state, nd::NewTaskState::Withdrawn);
    assert_eq!(f.comments(), before + 2);
}

// PND-FR-OHTJ / PND-FR-FMRO: no open proposal, and a malformed update, refuse.
#[test]
fn an_update_without_an_open_proposal_or_malformed_is_refused() {
    let f = Fixture::new();
    let none = f
        .call(serde_json::json!({"rationale": RATIONALE, "update": {"action": "withdraw"}}))
        .unwrap_err();
    assert_eq!(none, ToolRefusal::InvalidArguments(NO_OPEN_PROPOSAL));
    f.call(new_draft("a", 1, 2)).unwrap();
    for update in [
        serde_json::json!({"rationale": RATIONALE, "update": {}}),
        serde_json::json!({"rationale": RATIONALE, "update": {"action": "rename"}}),
        serde_json::json!({"rationale": RATIONALE, "update": {"action": "change"}}),
        serde_json::json!({"rationale": RATIONALE, "update": {"action": "withdraw"}, "name": "x"}),
    ] {
        assert_eq!(f.call(update).unwrap_err(), ToolRefusal::InvalidArguments(UPDATE_MALFORMED));
    }
    let same = f
        .call(serde_json::json!({"rationale": RATIONALE, "update": {"action": "change"}, "name": "a"}))
        .unwrap_err();
    assert_eq!(same, ToolRefusal::InvalidArguments(NO_CHANGE));
    assert_eq!(f.proposals()[0].revision, 1);
}

static PND_LOG: LogBuffer = LogBuffer::new();

// PND-FR-HGCC / PND-FR-RXRE: one INFO on success and one WARN on refusal, under
// `ai` and `backend`, carrying no name, body, or rationale.
#[test]
fn each_call_is_logged_without_the_name_the_body_or_the_rationale() {
    let f = Fixture::new();
    let args = serde_json::json!({
        "rationale": "ZEBRA-RATIONALE <spoken>x</spoken>",
        "name": "ZEBRA-NAME",
        "body": "ZEBRA-BODY",
        "position": 1,
        "total": 2,
    });
    block_on(f.tool().with_buffer(&PND_LOG).call(serde_json::from_value(args.clone()).unwrap()))
        .unwrap();
    block_on(f.tool().with_buffer(&PND_LOG).call(serde_json::from_value(args).unwrap()))
        .unwrap_err();
    let ai = records(&PND_LOG, Domain::Ai);
    let backend = records(&PND_LOG, Domain::Backend);
    assert!(ai.iter().any(|r| r.level == LogLevel::Info));
    assert!(ai.iter().any(|r| r.level == LogLevel::Warn));
    assert!(!backend.is_empty());
    let text = serde_json::to_string(&ai).unwrap();
    // The markers stand for user content, and an assertion message names
    // none of them.
    for marker in ["ZEBRA-RATIONALE", "ZEBRA-NAME", "ZEBRA-BODY"] {
        assert!(!text.contains(marker), "a log record carries a marked value");
    }
    assert!(text.contains(&f.task_id));
}

// PND-FR-YPCH: the result a second call of one reply is told.
#[test]
fn a_second_call_in_one_reply_is_told_one_at_a_time() {
    assert!(ONE_AT_A_TIME.contains("Only one new task"));
}
