//! What follows an accepted edit on the branch of a task (`EDN-edit-destination.md`
//! EDN-FR-JNTL, EDN-FR-DZOC): the note to a run that works there, or the push into
//! the open pull request. GitHub is scripted.

use tauri::Listener;

use super::pull_request_support::*;
use super::*;
use crate::edit_destination::{self, EditDestination, EDIT_PUSH_FAILED};
use crate::graduation::live_turn::{begin, next_generation, LiveTurn};

const FILE: &str = "src/panel.ts";

/// Write a text on the stream, as an acceptance does.
fn accept_on(fx: &Fixture, stream: &crate::streams::WorkStream, text: &str) {
    let state = fx.app.state::<crate::project::ProjectState>();
    let root = state.require_root().unwrap();
    let place = EditDestination::Stream { stream_id: stream.id.clone() };
    let target = edit_destination::target_of(&fx.app, &root, &place).unwrap();
    let path = stream.worktree().join(FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    edit_destination::after_write(&fx.app, &target, FILE, false);
}

fn failures(fx: &Fixture) -> Arc<Mutex<Vec<serde_json::Value>>> {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sink = heard.clone();
    fx.app.listen(EDIT_PUSH_FAILED, move |event| {
        sink.lock().unwrap().push(serde_json::from_str(event.payload()).unwrap());
    });
    heard
}

// EDN-FR-DZOC: an accepted edit goes into the pull request while that is open, and a
// push that fails is said and changes nothing of the accept.
#[test]
fn an_accepted_edit_goes_into_the_open_pull_request() {
    let fx = Fixture::new();
    let remote = bind(&fx);
    let stream = fx.stream("editor");
    let heard = failures(&fx);
    accept_on(&fx, &stream, "one\n");
    assert!(remote.pushed().is_empty(), "there is no pull request");

    let run = complete(&fx, &ready_run(&fx, &stream));
    let number = run.pull_request.expect("a pull request").number;
    let first = remote.pushed().len();
    accept_on(&fx, &stream, "two\n");
    let expected = (stream.branch.clone(), format!("Edit {FILE}"));
    assert_eq!(remote.pushed()[first..], [expected]);
    // A recovery that finds the commit pushes nothing again.
    accept_on(&fx, &stream, "two\n");
    assert_eq!(remote.pushed().len(), first + 1);
    assert!(heard.lock().unwrap().is_empty());

    remote.fail_push(crate::github_tokens::ERR_TOKEN_MISSING);
    accept_on(&fx, &stream, "three\n");
    assert_eq!(
        *heard.lock().unwrap(),
        [serde_json::json!({ "name": "editor", "branch": stream.branch, "reason": "no_token" })]
    );

    remote.set_state(number, "closed");
    crate::graduation::refresh_run_pull_request(fx.app.clone(), run.id, Default::default())
        .unwrap();
    let before = remote.pushed().len();
    accept_on(&fx, &stream, "four\n");
    assert_eq!(remote.pushed().len(), before, "the pull request is closed");
}

// EDN-FR-JNTL, EDN-FR-DZOC: a run that works on the branch is told in place of a push,
// where its turn takes a message.
#[test]
fn a_run_that_works_there_is_told_and_nothing_is_pushed() {
    for steerable in [true, false] {
        let fx = Fixture::new();
        let remote = bind(&fx);
        let stream = fx.stream("editor");
        let mut run = fx.enqueue(&stream, "Add the panel.");
        run.state = GraduationRunState::Working;
        crate::graduation::save_run(&fx.app, &mut run).unwrap();
        crate::streams::claim_stream(&fx.app, &stream.id, &run.id).unwrap();
        let turn = LiveTurn {
            turn_kind: "work".into(),
            backend: crate::implementation_agents::AgentIdentity::Cli {
                vendor: "claude_code".into(),
            },
            steerable,
            delivery: Default::default(),
        };
        begin(&run.id, next_generation(), turn);
        accept_on(&fx, &stream, "one\n");
        let told = fx.reload(&run.id).steering;
        let modes: Vec<_> = told.iter().map(|entry| entry.mode.as_str()).collect();
        assert_eq!(modes, if steerable { vec!["after_step"] } else { vec![] });
        assert!(told.iter().all(|entry| entry.text.contains(FILE)));
        assert!(remote.pushed().is_empty());
    }
}

/// A document of the project with one accepted edit that waits for the start of `task`.
fn edit_that_waits(fx: &Fixture, task: &str) {
    use crate::prompt_proposals as proposals;
    use crate::scanning::{ArtifactType, Assignment, LibraryAssignments, Scope};
    let state = fx.app.state::<crate::project::ProjectState>();
    let (root, store) = (state.require_root().unwrap(), state.require_store().unwrap());
    let mut types = LibraryAssignments::default();
    let doc = Assignment { artifact_type: ArtifactType::Doc, scope: Scope::File };
    types.assignments.insert("notes.md".into(), doc);
    std::fs::create_dir_all(root.path().join(".synthesis")).unwrap();
    let text = toml::to_string(&types).unwrap();
    std::fs::write(root.path().join(".synthesis/library.toml"), text).unwrap();
    std::fs::write(root.path().join("notes.md"), "old\n").unwrap();
    fx.commit_all("notes");
    let by = crate::comments::Participant::Human {
        login: "me".into(),
        display_name: None,
        email: None,
        account_id: None,
    };
    let agent = crate::comments::Participant::synthesis();
    let thread = crate::comments::open_discussion_in(
        &store,
        &root,
        &crate::comments::DiscussionTarget::Artifact { artifact_id: "notes.md".into() },
        None,
        "Change it.".into(),
        Vec::new(),
        crate::comments::Stamp { by: &by, at: "2026-01-01T00:00:00Z" },
    )
    .unwrap();
    let new = proposals::NewPromptProposal {
        artifact_id: "notes.md",
        change: proposals::ProposedChange::Content("new\n"),
        rationale: "It is old.",
        agent: &agent,
        thread_id: &thread.id,
    };
    let made = proposals::record_prompt_proposal(&fx.app, &root, &store, new).unwrap();
    let start = EditDestination::TaskStart { item_id: format!("task:{task}") };
    proposals::set_destination(&fx.app, &store, &made.id, start).unwrap();
    let hunk = proposals::HunkByTool {
        proposal_id: &made.id,
        hunk_id: &made.ledger[0].id,
        by: &by,
        instruction_line: None,
    };
    let tracker = crate::artifacts::ContentTracker::default();
    proposals::accept_hunk_in_process(&fx.app, &root, &store, hunk, &tracker).unwrap();
    // The store of this fixture is the worktree, and a direct run needs a clean one.
    fx.commit_all("store");
}

// EDN-FR-XHOI: the author can start a task from its page, on a stream or in the active
// worktree. Each start writes the edit that waits for it before the run works.
#[test]
fn a_start_from_the_page_of_a_task_writes_the_edit_that_waits() {
    for is_direct in [false, true] {
        let fx = Fixture::new();
        fx.allow_execution();
        fx.app.manage(crate::artifacts::ContentTracker::default());
        fx.app.state::<GraduationState>().set_loop_enabled(false);
        let task = fx.committed_task("notes");
        edit_that_waits(&fx, &task);
        let stream = fx.stream("editor");
        let root = if is_direct {
            fx.start_direct(&task).expect("started");
            fx.root()
        } else {
            let (app, id) = (fx.app.clone(), stream.id.clone());
            let key = Default::default();
            let keep = StandingWork::Keep;
            crate::graduation::start_graduation(app, task, id, keep, None, None, key).unwrap();
            stream.worktree()
        };
        assert_eq!(std::fs::read_to_string(root.join("notes.md")).unwrap(), "new\n");
        let repo = git2::Repository::open(&root).unwrap();
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.summary().ok().flatten(), Some("Edit notes.md"));
    }
}
