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
