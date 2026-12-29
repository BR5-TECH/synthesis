//! Tests for `RDT-read-task-tool.md`.
//!
//! The group-wide claims of `TLC-tool-conventions.md` are swept over every tool
//! at once in `../tests.rs`. What is here is this tool's own behaviour: which
//! version it reads, what it will not read, and what it refuses.

use rig::tool::PortableTool;
use tauri::Manager;

use super::*;
use crate::logging::{Domain, LogBuffer, LogFilter, LogLevel};
use crate::tasks::TaskStatus;
use crate::tools::tests::{agent_session, block_on};

// ---------------------------------------------------------------------------
// Fixture
// ---------------------------------------------------------------------------

struct TaskFixture {
    fixture: crate::tools::tests::Fixture,
    session: String,
    stored: crate::fs::RootFs,
    _store: tempfile::TempDir,
}

impl TaskFixture {
    fn new() -> Self {
        let fixture = crate::tools::tests::empty_project();
        // SBS-FR-NDTZ: in a store that the agent session does not reach.
        let (stored, store) = crate::tools::tests::mount_with_store(&fixture.app);
        let session = agent_session(&fixture.app, stored.path(), "task-read");
        TaskFixture { fixture, session, stored, _store: store }
    }

    fn root(&self) -> crate::fs::RootFs {
        self.stored.clone()
    }

    fn task(&self, name: &str, body: &str) -> String {
        let root = self.root();
        let created =
            crate::tasks::create_task_at_root(&root, Some(name)).expect("the scaffold completes");
        let id = created.task.id.clone();
        let prompt = created.task.prompt_path.clone().expect("a created task holds its prompt");
        crate::tasks::save_task_file_impl(&root, &id, &prompt, body).expect("the prompt writes");
        id
    }

    fn tool(&self) -> TaskReadTool<tauri::test::MockRuntime> {
        TaskReadTool::new(self.fixture.handle(), self.session.clone())
    }

    fn logged(&self, buffer: &'static LogBuffer) -> TaskReadTool<tauri::test::MockRuntime> {
        TaskReadTool::with_buffer(self.fixture.handle(), self.session.clone(), buffer)
    }

    fn read(&self, task_id: &str) -> Result<ReadTaskOutput, ToolRefusal> {
        block_on(self.tool().call(ReadTaskArgs {
            task_id: task_id.into(),
            offset: None,
            limit: None,
        }))
    }
}

// ---------------------------------------------------------------------------
// RDT-FR-01, RDT-FR-02: the contract surface
// ---------------------------------------------------------------------------

/// RDT-FR-01, PVC-FR-RWDM: a `rig` portable tool under the documented name.
#[test]
fn is_a_portable_tool_named_read_change() {
    let fixture = TaskFixture::new();
    assert_eq!(NAME, "read_task");
    assert_eq!(<TaskReadTool<tauri::test::MockRuntime> as PortableTool>::NAME, NAME);
    assert_eq!(rig::tool::tool_definition(&fixture.tool()).name, NAME);
}

// PVC-FR-ODXM, PVC-FR-CUAT: the output keeps the stored status `graduated`, so
// the description tells the model what it means. The description is the quote
// of the spec, byte for byte.
#[test]
fn the_description_says_what_the_stored_status_means_and_is_the_spec_quote() {
    const SPEC: &str = include_str!("../../../../specifications/tools/RDT-read-task-tool.md");
    assert!(DESCRIPTION.contains("A status of `graduated` means the task is implemented."));
    assert!(SPEC.contains(&format!("\n> {DESCRIPTION}\n")), "the RDT quote differs");
}

/// RDT-FR-02, PVC-FR-SQAF: the fixed description, and a schema declaring
/// `task_id`, `offset`, and `limit` alone. The aliases of `task_id` are not in it.
#[test]
fn definition_declares_three_parameters_and_no_other() {
    let fixture = TaskFixture::new();
    let definition = rig::tool::tool_definition(&fixture.tool());
    assert_eq!(definition.description, DESCRIPTION);

    let schema = definition.parameters;
    assert_eq!(schema["required"], serde_json::json!(["task_id"]));
    assert_eq!(schema["properties"]["task_id"]["description"], TASK_ID_DESCRIPTION);
    assert_eq!(schema["properties"]["offset"]["description"], OFFSET_DESCRIPTION);
    assert_eq!(schema["properties"]["limit"]["description"], LIMIT_DESCRIPTION);
    assert_eq!(schema["properties"]["offset"]["type"], "integer");
    assert_eq!(schema["properties"]["limit"]["type"], "integer");
    // RDT-FR-04: nothing here selects a version.
    let properties = schema["properties"].as_object().expect("an object");
    assert_eq!(properties.len(), 3, "three parameters and no other");
    for absent in [
        "version",
        "entryId",
        "entry_id",
        "revision",
        "at",
        "path",
        "draftId",
        "draft_id",
        "changeId",
        "change_id",
    ] {
        assert!(properties.get(absent).is_none(), "{absent} is not a parameter");
    }
}

// ---------------------------------------------------------------------------
// RDT-FR-03 … RDT-FR-04: which version, and which files
// ---------------------------------------------------------------------------

/// RDT-FR-03: the live prompt as it stands on disk, before any index pass has
/// observed it.
#[test]
fn reads_the_newest_persisted_prompt_without_the_index() {
    let fixture = TaskFixture::new();
    let id = fixture.task("fresh", "# Plan\n\nthe first text\n");
    fixture.fixture.reindex();

    crate::tasks::save_task_file_impl(
        &fixture.root(),
        &id,
        "fresh.md",
        "# Plan\n\nthe newly saved text\n",
    )
    .expect("the prompt writes");
    // Deliberately no reindex: the tasks index still holds the older text.

    let output = fixture.read(&id).expect("reads");
    assert_eq!(output.content, "# Plan\n\nthe newly saved text\n");
    assert!(!output.content.contains("the first text"));
}

/// RDT-FR-04, RDT-FR-10: the live prompt and never a history snapshot, and no argument
/// reaches one.
#[test]
fn never_returns_a_history_snapshot() {
    let fixture = TaskFixture::new();
    let id = fixture.task("versioned", "# Plan\n\nthe live text\n");
    let dir = crate::tasks::task_dir(&fixture.root(), &id).expect("resolves");

    // Two entries whose payloads differ from the live prompt.
    for (entry, body) in [("e1", "the original text"), ("e2", "the superseded text")] {
        std::fs::write(
            dir.join("history").join(format!("{entry}.snapshot")),
            format!("# Plan\n\n{body}\n"),
        )
        .expect("write");
        std::fs::write(
            dir.join("history").join(format!("{entry}.toml")),
            format!("id = \"{entry}\"\n"),
        )
        .expect("write");
    }

    let output = fixture.read(&id).expect("reads");
    assert_eq!(output.content, "# Plan\n\nthe live text\n");
    assert!(!output.content.contains("original"));
    assert!(!output.content.contains("superseded"));

    // RDT-FR-10: an entry id, a prompt path, and a version selector each name no
    // task, so each is the unknown-task refusal rather than a snapshot.
    for not_an_id in ["e1", "e2", "versioned.md", "files/versioned.md", "e1.snapshot"] {
        assert_eq!(
            fixture.read(not_an_id).unwrap_err(),
            ToolRefusal::TaskNotFound,
            "{not_an_id:?} must not resolve to anything"
        );
    }
}

/// RDT-FR-04: a proposal candidate, a comment log, and a conversation log are
/// none of them reachable.
#[test]
fn never_returns_sibling_storage() {
    let fixture = TaskFixture::new();
    let id = fixture.task("surrounded", "# Plan\n\nthe live text\n");
    let dir = crate::tasks::task_dir(&fixture.root(), &id).expect("resolves");
    std::fs::write(dir.join("proposals").join("p1.md"), "the candidate text\n").expect("write");
    std::fs::write(dir.join("proposals").join("p.content"), "the comment text\n").expect("write");
    std::fs::write(dir.join("conversation.jsonl"), "the conversation text\n").expect("write");

    let output = fixture.read(&id).expect("reads");
    assert_eq!(output.content, "# Plan\n\nthe live text\n");
    for leaked in ["candidate", "comment", "conversation"] {
        assert!(!output.content.contains(leaked));
    }
}

// ---------------------------------------------------------------------------
// RDT-FR-05, RDT-FR-07 … RDT-FR-08: the result's shape
// ---------------------------------------------------------------------------

/// RDT-FR-05, RDT-FR-07: a structured record carrying exactly the five documented fields.
// PVC-FR-TKJW, RDT-FR-01: the id of the change is `task_id` on the wire.
#[test]
fn output_is_a_record_of_exactly_five_fields() {
    let fixture = TaskFixture::new();
    let id = fixture.task("shape", "# Plan\n\nbody\n");

    let json = serde_json::to_value(fixture.read(&id).expect("reads")).expect("serialises");
    let mut keys: Vec<_> = json.as_object().expect("an object").keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, vec!["content", "name", "prompt_path", "status", "task_id"]);
    assert_eq!(json["task_id"], serde_json::json!(id));
    assert_eq!(json["name"], serde_json::json!("shape"));
    assert_eq!(json["prompt_path"], serde_json::json!("shape.md"));
    // RDT-FR-05, RDT-FR-07: `status` serialises as the wire spelling a model reads, not as
    // a `Debug` rendering of the enum.
    assert_eq!(json["status"], serde_json::json!("active"));
    assert_eq!(json["content"], serde_json::json!("# Plan\n\nbody\n"));
}

/// RDT-FR-06: with no `offset` and no `limit`, the complete prompt, whatever
/// its size.
#[test]
fn returns_the_complete_prompt() {
    let fixture = TaskFixture::new();
    let body = format!("# Plan\n\n{}\n", "a long line of prompt text. ".repeat(80_000));
    assert!(body.len() > 2_000_000, "a prompt worth calling large");
    let id = fixture.task("large", &body);

    let output = fixture.read(&id).expect("reads");
    assert_eq!(output.content, body, "byte-for-byte, with no truncation");
}

fn read_range(
    fixture: &TaskFixture,
    id: &str,
    offset: serde_json::Value,
    limit: serde_json::Value,
) -> ReadTaskOutput {
    let args: ReadTaskArgs = serde_json::from_value(serde_json::json!({
        "task_id": id,
        "offset": offset,
        "limit": limit,
    }))
    .expect("decodes");
    block_on(fixture.tool().call(args)).expect("reads")
}

/// RDT-FR-VQYO: `offset` and `limit` select lines with the meaning of
/// `read_file`, each line keeping its own terminator.
#[test]
fn a_range_returns_the_selected_lines() {
    let fixture = TaskFixture::new();
    let id = fixture.task("ranged", "zero\none\ntwo\nthree");
    let null = serde_json::Value::Null;

    assert_eq!(read_range(&fixture, &id, 1.into(), 2.into()).content, "one\ntwo\n");
    assert_eq!(read_range(&fixture, &id, 2.into(), null.clone()).content, "two\nthree");
    assert_eq!(read_range(&fixture, &id, null.clone(), 1.into()).content, "zero\n");
    // RFT-FR-07, RFT-FR-08: the same clamps, and lenient spellings.
    assert_eq!(read_range(&fixture, &id, (-4).into(), 0.into()).content, "zero\n");
    assert_eq!(read_range(&fixture, &id, "3".into(), 50.into()).content, "three");
    // RFT-FR-09: an offset at or past the end is empty text, not a refusal.
    assert_eq!(read_range(&fixture, &id, 4.into(), null.clone()).content, "");
    assert_eq!(read_range(&fixture, &id, 99.into(), 1.into()).content, "");
}

/// RDT-FR-ANEC: a range read returns the same metadata as a whole read.
#[test]
fn a_range_read_keeps_the_metadata() {
    let fixture = TaskFixture::new();
    let id = fixture.task("meta", "a\nb\nc\n");
    let whole = fixture.read(&id).expect("reads");
    let part = read_range(&fixture, &id, 1.into(), 1.into());
    assert_eq!(part.content, "b\n");
    assert_eq!(
        (part.task_id, part.name, part.status, part.prompt_path),
        (whole.task_id, whole.name, whole.status, whole.prompt_path)
    );
}

/// RDT-FR-07: no field about how the author is managing the task.
#[test]
fn omits_the_management_fields() {
    let fixture = TaskFixture::new();
    let id = fixture.task("managed", "# Plan\n\nbody\n");
    let json = serde_json::to_value(fixture.read(&id).expect("reads")).expect("serialises");
    for absent in [
        "destinationRoot",
        "destination_root",
        "createdAt",
        "created_at",
        "updatedAt",
        "updated_at",
        "folder",
        "build",
        "hasPendingProposal",
        "inconsistent",
    ] {
        assert!(json.get(absent).is_none(), "{absent} is omitted");
    }
    // TLC-FR-07: a model that reached for the camelCase spelling of the one
    // multi-word argument in this group is forgiven rather than failed at the
    // decode, which would never even reach a clean `InvalidArgs`.
    let aliased: ReadTaskArgs =
        serde_json::from_value(serde_json::json!({ "draftId": "abc" })).expect("the alias decodes");
    assert_eq!(aliased.task_id, "abc");
}

/// RDT-FR-08: every retained status reads on identical terms, and a rename or an
/// archive is reflected at once.
#[test]
fn reads_every_status_and_reports_the_current_record() {
    let fixture = TaskFixture::new();
    let active = fixture.task("still active", "# Plan\n\nactive body\n");
    let archived = fixture.task("retired", "# Plan\n\narchived body\n");
    crate::tasks::set_task_status_impl(&fixture.root(), &archived, TaskStatus::Archived)
        .expect("archives");

    assert_eq!(fixture.read(&active).expect("reads").status, TaskStatus::Active);
    let a = fixture.read(&archived).expect("an archived task reads identically");
    assert_eq!(a.status, TaskStatus::Archived);
    assert_eq!(a.content, "# Plan\n\narchived body\n");

    crate::tasks::rename_task_impl(&fixture.root(), &active, "renamed now").expect("renames");
    crate::tasks::set_task_status_impl(&fixture.root(), &active, TaskStatus::Archived)
        .expect("archives");
    let after = fixture.read(&active).expect("reads");
    assert_eq!(after.name, "renamed now");
    assert_eq!(after.status, TaskStatus::Archived);
    assert_eq!(after.prompt_path, "renamed now.md", "the rename moved the file");
    assert_eq!(after.content, "# Plan\n\nactive body\n", "content is untouched");
}

/// RDT-FR-09, RDT-FR-10: the prompt path is informational, and the id
/// `search_tasks` returns loads unchanged.
#[test]
fn prompt_path_is_informational_and_the_id_round_trips() {
    let fixture = TaskFixture::new();
    let id = fixture.task("round trip", "# Plan\n\nteardown\n");
    fixture.fixture.reindex();

    let matches = block_on(
        crate::tools::task_search::TaskSearchTool::new(
            fixture.fixture.handle(),
            fixture.session.clone(),
        )
        .call(crate::tools::task_search::TaskSearchArgs { query: "teardown".into(), limit: None }),
    )
    .expect("searches")
    .tasks;
    assert_eq!(matches.len(), 1);

    // RDT-FR-10: the id carries forward unchanged.
    let output = fixture.read(&matches[0].task_id).expect("reads");
    assert_eq!(output.task_id, id);

    // RDT-FR-09: the prompt path is not a `read_file` path to this prompt.
    let access = fixture
        .fixture
        .app
        .state::<crate::fs::FsAccessState>()
        .agent_session(&fixture.session)
        .expect("a session is open");
    assert!(
        crate::tools::file_read::read(
            &access,
            &fixture.root(),
            &[],
            &crate::tools::file_read::ReadFileArgs {
                path: output.prompt_path.clone(),
                offset: None,
                limit: None,
            },
        )
        .is_err_and(|refusal| refusal == ToolRefusal::FileNotFound),
        "a task-relative path names no project file"
    );
}

// ---------------------------------------------------------------------------
// RDT-FR-11 … RDT-FR-14: refusals
// ---------------------------------------------------------------------------

/// RDT-FR-11: a blank id is the retryable `InvalidArgs` refusal.
#[test]
fn blank_id_refuses_as_invalid_arguments() {
    let fixture = TaskFixture::new();
    for id in ["", "   ", "\n\t"] {
        let error = fixture.read(id).expect_err("a blank id refuses");
        assert_eq!(error, ToolRefusal::InvalidArguments(TASK_ID_BLANK));
        let execution = error.to_execution_error();
        assert_eq!(execution.kind(), rig::tool::ToolErrorKind::InvalidArgs);
        assert_eq!(execution.retryable(), Some(true));
    }
}

/// RDT-FR-12: an id no task carries is the retryable `NotFound` refusal.
#[test]
fn unknown_id_refuses_as_not_found() {
    let fixture = TaskFixture::new();
    fixture.task("present", "# Plan\n\nbody\n");

    for id in ["01JQZ0000000000000000000AA", "not-a-task-id", "../../etc/passwd"] {
        let error = fixture.read(id).expect_err("an unknown id refuses");
        assert_eq!(error, ToolRefusal::TaskNotFound, "for {id:?}");
        let execution = error.to_execution_error();
        assert_eq!(execution.kind(), rig::tool::ToolErrorKind::NotFound);
        assert_eq!(execution.retryable(), Some(true), "a different id reaches a task that exists");
    }
}

/// RDT-FR-13: an inconsistent task is the retryable `Other` refusal, nothing is
/// repaired, and a valid task still reads.
#[test]
fn inconsistent_task_refuses_without_repairing_anything() {
    let fixture = TaskFixture::new();
    let broken = fixture.task("broken", "# Plan\n\nbody\n");
    let fine = fixture.task("fine", "# Plan\n\nother body\n");
    let dir = crate::tasks::task_dir(&fixture.root(), &broken).expect("resolves");
    std::fs::write(dir.join("files").join("intruder.md"), "# second\n").expect("write");

    let before = crate::tools::tests::tree_snapshot(&dir);
    let error = fixture.read(&broken).expect_err("an inconsistent task refuses");
    assert_eq!(error, ToolRefusal::TaskInconsistent);
    let execution = error.to_execution_error();
    assert_eq!(execution.kind(), rig::tool::ToolErrorKind::Other);
    assert_eq!(execution.retryable(), Some(true), "naming another task is what helps");
    assert_eq!(
        before,
        crate::tools::tests::tree_snapshot(&dir),
        "nothing deleted, moved, rewritten, or chosen as the prompt"
    );
    // TLC-FR-09: no part of the task reaches the message.
    let message = error.to_string();
    assert!(!message.contains("intruder"));
    assert!(!message.contains("body"));

    assert!(fixture.read(&fine).is_ok(), "a different task still reads");
}

/// RDT-FR-18: a prompt that is present and structurally sound but does not
/// decode as text is its own refusal, and emphatically **not** "no task exists
/// with that ID".
///
/// The task is there, its `files/` holds exactly one file, and the model's id
/// was right — so the two refusals either side of this one would each say
/// something false about it.
#[test]
fn an_unreadable_prompt_is_neither_missing_nor_inconsistent() {
    let fixture = TaskFixture::new();
    let id = fixture.task("binary", "# Plan\n\nreadable for now\n");
    let dir = crate::tasks::task_dir(&fixture.root(), &id).expect("resolves");
    // Invalid UTF-8 in the one file the task holds. The file set is still the
    // single prompt DRS-FR-11 requires.
    std::fs::write(dir.join("files").join("binary.md"), [0xff, 0xfe, 0x00, 0x9f]).expect("write");

    let error = fixture.read(&id).expect_err("an unreadable prompt refuses");
    assert_eq!(error, ToolRefusal::TaskPromptUnreadable);
    let execution = error.to_execution_error();
    assert_eq!(execution.kind(), rig::tool::ToolErrorKind::Other);
    assert_eq!(execution.retryable(), Some(true));

    // The two neighbouring sentences would each be a falsehood here.
    let message = error.to_string();
    assert_ne!(message, crate::tools::TASK_NOT_FOUND);
    assert_ne!(message, crate::tools::TASK_INCONSISTENT);
    assert!(!message.contains("No task exists"));
    // TLC-FR-09 / RFT-FR-15: not one byte of the file reaches the message.
    assert!(message.is_ascii(), "no byte of the prompt in the refusal");

    // And the task still resolves as a record — which is what makes "no task
    // exists with that ID" the wrong answer.
    assert!(crate::tasks::task_record(&fixture.root(), &id).is_ok());
}

/// DST-FR-13 / RDT-FR-18 together: an unreadable prompt is never offered by
/// `search_tasks` in the first place, so the two tools cannot disagree.
///
/// A prompt that does not decode contributes no chunks to any index
/// (BMI-FR-09), so there is no hit for the search to resolve and no row the
/// model could carry to a `read_task` that then refuses.
#[test]
fn an_unreadable_prompt_is_never_offered_by_search() {
    let fixture = TaskFixture::new();
    let ok = fixture.task("fine", "# Plan\n\nteardown here\n");
    let bad = fixture.task("broken", "# Plan\n\nteardown here too\n");
    fixture.fixture.reindex();

    let dir = crate::tasks::task_dir(&fixture.root(), &bad).expect("resolves");
    std::fs::write(dir.join("files").join("broken.md"), [0xff, 0xfe, 0x00]).expect("write");
    fixture.fixture.reindex();

    let matches = block_on(
        crate::tools::task_search::TaskSearchTool::new(
            fixture.fixture.handle(),
            fixture.session.clone(),
        )
        .call(crate::tools::task_search::TaskSearchArgs { query: "teardown".into(), limit: None }),
    )
    .expect("searches")
    .tasks;
    assert_eq!(matches.len(), 1, "only the readable task is offered");
    assert_eq!(matches[0].task_id, ok);
}

/// RDT-FR-12, second clause: an id belonging to a task in a *different*
/// worktree is the unknown-task refusal.
///
/// The one unknown-id case that could plausibly succeed by accident, because it
/// is the only one where a real task directory exists somewhere on disk.
#[test]
fn a_task_of_another_worktree_is_not_found() {
    let elsewhere = TaskFixture::new();
    let foreign = elsewhere.task("foreign", "# Plan\n\nanother worktree\n");
    assert!(elsewhere.read(&foreign).is_ok(), "it reads in its own worktree");

    let fixture = TaskFixture::new();
    fixture.task("local", "# Plan\n\nthis worktree\n");
    let error = fixture.read(&foreign).expect_err("a foreign task is not found here");
    assert_eq!(error, ToolRefusal::TaskNotFound);
    // And nothing was created under this worktree's tasks root in the attempt.
    let strays =
        std::fs::read_dir(fixture.root().synthesis_root().path().join(".synthesis/drafts"))
            .expect("the tasks root exists")
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy() == foreign)
            .count();
    assert_eq!(strays, 0, "no directory was composed from the id");
}

/// RDT-FR-06: an empty prompt is a success carrying empty content.
#[test]
fn an_empty_prompt_reads_as_empty_content() {
    let fixture = TaskFixture::new();
    let id = fixture.task("blank", "");
    let output = fixture.read(&id).expect("an empty prompt is not a failure");
    assert_eq!(output.content, "");
    assert_eq!(output.prompt_path, "blank.md");
}

/// RDT-FR-15: a task created since the last pass reads, and one deleted since a
/// search named it refuses.
#[test]
fn answers_from_disk_rather_than_from_the_index() {
    let fixture = TaskFixture::new();
    let id = fixture.task("unindexed", "# Plan\n\nbody\n");
    // No pass has ever seen this task.
    assert_eq!(fixture.read(&id).expect("reads anyway").content, "# Plan\n\nbody\n");

    fixture.fixture.reindex();
    crate::tasks::delete_task_impl(&fixture.root(), &fixture.root(), &id).expect("deletes");
    // The index still holds it; the tool does not.
    assert_eq!(fixture.read(&id).unwrap_err(), ToolRefusal::TaskNotFound);
}

// ---------------------------------------------------------------------------
// RDT-FR-16, RDT-FR-17: read-only posture and logging
// ---------------------------------------------------------------------------

/// RDT-FR-16: reading changes nothing, `updated_at` included.
#[test]
fn is_read_only() {
    let fixture = TaskFixture::new();
    let a = fixture.task("one", "# Plan\n\nbody\n");
    let b = fixture.task("two", "# Plan\n\nother\n");
    let root = fixture.root();
    let updated_before = crate::tasks::task_record(&root, &a).expect("resolves").updated_at;

    let before = crate::tools::tests::both_snapshots(&root);
    for _ in 0..5 {
        fixture.read(&a).expect("reads");
        fixture.read(&b).expect("reads");
        let _ = fixture.read("nope");
    }
    assert_eq!(
        before,
        crate::tools::tests::both_snapshots(&root),
        "no prompt, record, history, proposal, comment log, or conversation changed"
    );
    assert_eq!(
        crate::tasks::task_record(&root, &a).expect("resolves").updated_at,
        updated_before,
        "reading is not activity on the task"
    );
}

static RDT_BUFFER: LogBuffer = LogBuffer::new();

/// RDT-FR-17: the records name the tool, the id, and the byte count, and carry
/// no returned field.
#[test]
fn logs_the_task_id_and_no_returned_material() {
    let fixture = TaskFixture::new();
    let id = fixture.task("SecretName", "# Plan\n\nconfidential prompt body\n");
    RDT_BUFFER.clear();

    let tool = fixture.logged(&RDT_BUFFER);
    let output =
        block_on(tool.call(ReadTaskArgs { task_id: id.clone(), offset: None, limit: None }))
            .expect("reads");
    block_on(tool.call(ReadTaskArgs {
        task_id: "  missing-task  ".into(),
        offset: None,
        limit: None,
    }))
    .expect_err("refuses");

    // Querying either domain returns the same two records — a tool call is
    // work the backend performs because a model asked for it, and a reader
    // filtering on either should see it.
    let of_domain = |domain: Domain| {
        RDT_BUFFER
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
    };
    let records = of_domain(Domain::Ai);
    assert_eq!(records.len(), 2, "one success and one refusal");
    assert_eq!(records, of_domain(Domain::Backend), "both domains return the same two records",);
    let success = records.iter().find(|r| r.level == LogLevel::Info).expect("an INFO record");
    assert_eq!(success.fields["tool"], serde_json::json!(NAME));
    assert_eq!(success.fields["task_id"], serde_json::json!(id));
    assert_eq!(success.fields["bytes"], serde_json::json!(output.content.len()));
    // Pin the exact key set, so a field added to the shared helpers for another
    // tool cannot silently widen what this one records.
    assert_eq!(crate::tools::tests::sorted_keys(success), vec!["bytes", "task_id", "tool"],);

    let refusal = records.iter().find(|r| r.level == LogLevel::Warn).expect("a WARN record");
    assert_eq!(refusal.fields["reason"], serde_json::json!("task_not_found"));
    assert_eq!(
        crate::tools::tests::sorted_keys(refusal),
        vec!["reason", "retryable", "task_id", "tool"],
    );
    assert_eq!(
        refusal.fields["task_id"],
        serde_json::json!("  missing-task  "),
        "as the model composed it, padding and all"
    );

    // RDT-FR-17: no prompt, name, status, or prompt path in any record.
    for record in &records {
        let blob = serde_json::to_string(&record.fields).expect("serialises") + &record.message;
        for leaked in ["SecretName", "confidential", "prompt body", "# Plan", ".md", "active"] {
            assert!(!blob.contains(leaked), "{leaked:?} leaked into a log record: {blob}");
        }
    }
}

static RDT_BOUND_BUFFER: LogBuffer = LogBuffer::new();

/// RDT-FR-17: a pathological id is recorded as its first 512 characters and an
/// ellipsis, so the record keeps the tool name and the reason.
#[test]
fn logs_a_bounded_task_id() {
    let fixture = TaskFixture::new();
    RDT_BOUND_BUFFER.clear();

    block_on(fixture.logged(&RDT_BOUND_BUFFER).call(ReadTaskArgs {
        task_id: "x".repeat(20_000),
        offset: None,
        limit: None,
    }))
    .expect_err("refuses");

    let records = RDT_BOUND_BUFFER
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 1000)
        .expect("the buffer answers")
        .records;
    let record = records.first().expect("a record");
    let logged = record.fields["task_id"].as_str().expect("a string");
    assert_eq!(logged.chars().count(), 513, "512 characters and the ellipsis");
    assert!(logged.ends_with('…'));
    assert_eq!(record.fields["tool"], serde_json::json!(NAME));
    assert_eq!(record.fields["reason"], serde_json::json!("task_not_found"));
}

// RDT-FR-IDKC: the list of the images stands in a field of its own.
#[test]
fn the_images_of_a_prompt_are_listed_beside_it() {
    let fixture = TaskFixture::new();
    let plain = fixture.task("plain", "No picture.\n");
    assert_eq!(fixture.read(&plain).unwrap().images, None);

    let id = fixture.task("pictures", "x");
    let stored = crate::task_assets::store_image_impl(
        &fixture.root(),
        &id,
        "image/png",
        Some("a.png"),
        &{
            use base64::Engine as _;
            base64::engine::general_purpose::STANDARD
                .encode(crate::document_images::tests::png("a"))
        },
        &|_: &str| {},
    )
    .expect("stored");
    let (uri, encoded) = crate::document_images::tests::data_uri("e");
    let prompt = crate::tasks::require_prompt(&fixture.root(), &id).unwrap();
    let body = format!("![A]({})\n![E]({uri})\n![P](docs/a.png)\n", stored.reference);
    crate::tasks::save_task_file_impl(&fixture.root(), &id, &prompt, &body).unwrap();
    let output = fixture.read(&id).unwrap();
    assert!(!output.content.contains(&encoded[..40]), "{}", output.content);
    let images = output.images.expect("a list");
    assert!(
        images.contains(&format!("1. {} \"A\" (image/png, 9 bytes)", stored.reference)),
        "{images}"
    );
    assert!(images.contains("3. docs/a.png \"P\": outside the project"), "{images}");
}
