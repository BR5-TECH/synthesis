//! The rules that choose a destination (`EDN-edit-destination.md`). What an accept
//! does there is in `crate::prompt_proposals`.

use std::collections::{BTreeSet, HashSet};

use super::options::{default_of, fitting, touched_features, OpenTask};
use super::*;
use crate::text_hunks::anchors::HunkKind;
use crate::text_hunks::hunks::{plan, DiagramForm, ProposedHunk};

fn option(destination: EditDestination, fits: bool, is_main: bool) -> DestinationOption {
    DestinationOption {
        name: destination.kind().into(),
        branch: None,
        is_task: false,
        fits,
        busy: false,
        is_main,
        destination,
    }
}

fn stream(id: &str) -> EditDestination {
    EditDestination::Stream { stream_id: id.into() }
}

fn start(id: &str) -> EditDestination {
    EditDestination::TaskStart { item_id: id.into() }
}

// EDN-FR-NTFF, EDN-FR-HKXF: the active branch where it is no main
// branch, else the branch of the one task that fits, else the stream of the session.
// Two tasks that fit, and a task with no branch, give no default.
#[test]
fn the_default_is_the_first_place_that_fits() {
    use DestinationReason as R;
    let fit = |d| option(d, true, false);
    let other = |d| option(d, false, false);
    for (name, active_is_main, places, session, expected) in [
        (
            "work branch",
            false,
            vec![fit(stream("a"))],
            Some("b"),
            Some(("active", R::ActiveBranch)),
        ),
        (
            "one task",
            true,
            vec![fit(stream("a")), other(stream("b"))],
            Some("b"),
            Some(("a", R::Task)),
        ),
        ("no branch yet", true, vec![fit(start("t1"))], None, None),
        ("two tasks", true, vec![fit(stream("a")), fit(stream("b"))], None, None),
        (
            "one with a branch and one with none",
            true,
            vec![fit(stream("a")), fit(start("t1"))],
            None,
            None,
        ),
        (
            "two tasks and a session",
            true,
            vec![fit(stream("a")), fit(stream("b")), other(stream("c"))],
            Some("c"),
            Some(("c", R::Session)),
        ),
        ("a session that is gone", true, vec![other(stream("a"))], Some("z"), None),
        ("nothing", true, vec![], None, None),
    ] {
        let mut options = places;
        options.push(option(EditDestination::Active, false, active_is_main));
        let found = default_of(&options, session).map(|(o, reason)| match o.destination {
            EditDestination::Stream { stream_id } => (stream_id, reason),
            other => (other.kind().to_string(), reason),
        });
        assert_eq!(found, expected.map(|(id, reason)| (id.to_string(), reason)), "{name}");
    }
}

// EDN-FR-BKER: the tasks of the topic come before the ones that cite the feature.
#[test]
fn a_task_fits_by_its_topic_or_else_by_the_feature_that_it_cites() {
    let task = |item: &str, text: &str, hld: &[&str]| OpenTask {
        item_id: item.into(),
        task_id: Some(text.into()),
        hld: hld.iter().map(|id| id.to_string()).collect(),
        ..OpenTask::default()
    };
    let tasks = [task("1", "d1", &["FA-1"]), task("2", "d2", &["FA-2"]), task("3", "d3", &[])];
    let features = BTreeSet::from(["FA-2".to_string()]);
    for (name, topic, expected) in [
        ("topic", vec!["d1"], vec!["1"]),
        ("citation", vec![], vec!["2"]),
        ("other", vec!["d9"], vec!["2"]),
    ] {
        let topic: HashSet<String> = topic.into_iter().map(String::from).collect();
        assert_eq!(fitting(&tasks, &topic, &features), expected, "{name}");
    }
}

// EDN-FR-BKER: an edit touches the features that its text holds, or else the feature
// that it stands in.
#[test]
fn an_edit_names_the_features_that_it_adds_or_changes() {
    let hld = "### Factory\n\n- **Roadmap.** <!-- id: FA-2 --> A plan.\n  It has items.\n- **Runs.** <!-- id: FA-3 --> A run.\n";
    let hunk = |before: Option<&str>, after: &str, after_text: Option<&str>| ProposedHunk {
        kind: if before.is_some() { HunkKind::Replace } else { HunkKind::Add },
        before: before.map(String::from),
        after: Some(after.into()),
        after_text: after_text.map(String::from),
        lead: None,
        trail: None,
        note: None,
        title: None,
        diagram: false,
        diagram_form: DiagramForm::default(),
    };
    let added = "\n- **Onboard.** <!-- id: FA-23 --> A project.";
    for (name, hunk, expected) in [
        ("a new feature", hunk(None, added, Some("A run.")), vec!["FA-23"]),
        ("a part of a feature", hunk(Some("It has items."), "It has rows.", None), vec!["FA-2"]),
        ("the head of a file", hunk(Some("### Factory"), "### The Factory", None), vec![]),
    ] {
        let mut ids = 0;
        let document = plan(hld, &[hunk], || {
            ids += 1;
            ids.to_string()
        })
        .expect("a hunk that fits");
        let hunks: Vec<_> = document.hunks.iter().collect();
        let found: Vec<String> = touched_features(hld, &hunks).into_iter().collect();
        assert_eq!(found, expected, "{name}");
    }
}

// EDN-FR-KLLN, EDN-FR-JNTL: the words for the agent of the conversation and for the
// agent of a run.
#[test]
fn the_place_and_the_note_are_said_in_words() {
    let landed = |destination, branch: Option<&str>| LandedAt {
        name: "Onboard".into(),
        branch: branch.map(String::from),
        destination,
    };
    assert_eq!(
        landed(stream("a"), Some("b/1")).sentence(None),
        "The accepted edits are on the branch `b/1`."
    );
    let waits = landed(start("t1"), None).sentence(None);
    assert!(waits.contains("start of the task \"Onboard\""), "{waits}");
    assert!(note_text("docs/HLD.md", false).contains("keep this text"));
    assert!(note_text("docs/HLD.md", true).contains("took back"));
}

// EDN-FR-BKER: the tasks of a topic are those of the accepted rows of a plan proposal
// that a comment of the same topic holds.
#[test]
fn a_task_of_the_topic_comes_from_an_accepted_row_of_it() {
    use serde_json::json;
    let comment = |id: &str, topic: Option<&str>, proposal: Option<&str>| {
        let attached = proposal.map(|p| {
            json!({ "kind": "mapPlanProposal", "proposalId": p, "discussionId": "d", "rowCount": 1 })
        });
        let comment = json!({
            "id": id, "author": { "kind": "human", "login": "me" }, "body": "x", "quotes": [],
            "attachments": attached.into_iter().collect::<Vec<_>>(), "topicId": topic,
            "createdAt": "2026-01-01T00:00:00Z",
        });
        serde_json::from_value::<crate::comments::Comment>(comment).unwrap()
    };
    let proposal = |id: &str, rows: &[(&str, &str)]| {
        let rows: Vec<_> = rows
            .iter()
            .map(|(task, state)| {
                json!({ "key": task, "kind": "new_draft", "state": state,
                    "fields": { "name": task, "body": "x" }, "result": { "draftId": task } })
            })
            .collect();
        let proposal = json!({ "id": id, "discussionId": "d", "commentId": "c",
            "createdAt": "2026-01-01T00:00:00Z", "rows": rows });
        serde_json::from_value::<crate::map_plan::MapPlanProposal>(proposal).unwrap()
    };
    let comments = [
        comment("edit", Some("a"), None),
        comment("plan", Some("a"), Some("p1")),
        comment("other", Some("b"), Some("p2")),
        comment("loose", None, None),
    ];
    let proposals = [
        proposal("p1", &[("mine", "accepted"), ("refused", "rejected")]),
        proposal("p2", &[("theirs", "accepted")]),
    ];
    let of = |id: &str| options::made_in_topic(&comments, &proposals, id);
    assert_eq!(of("edit"), HashSet::from(["mine".to_string()]));
    assert_eq!(of("other"), HashSet::from(["theirs".to_string()]));
    assert!(of("loose").is_empty());
}
