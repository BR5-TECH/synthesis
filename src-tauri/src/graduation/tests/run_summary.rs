//! The run summary that the review which ends the loop gives a run
//! (`../ai/GRL-graduation-loop.md` GRL-FR-FRNJ, GRL-FR-TKOD, GRL-FR-ECES; `GRD-graduation.md`
//! GRD-FR-UUGP), and the behaviors beside it (GRL-FR-BBYM, GRD-FR-NUSG).

use super::*;

/// A `ready` verdict that carries `summary` as its run summary.
pub(super) fn ready_with(summary: serde_json::Value) -> Turn {
    Turn::answering(Answer::RawResult(serde_json::json!({
        "verdict": "ready",
        "rationale": "The work answers the prompt.",
        "findings": [],
        "summary": summary,
    })))
}

// GRL-FR-FRNJ, GRD-FR-UUGP: a task run that completes on a `ready` review keeps
// the review's run summary, a trimmed title of one line and a description.
#[test]
fn a_completed_task_run_keeps_the_run_summary_of_its_ready_review() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        ready_with(serde_json::json!({
            "title": " Show an empty state ",
            "description": "## Summary\n\nThe panel says nothing is queued.\n",
        })),
    ]);

    let done = fx.drive(&run, dispatch);

    assert_eq!(done.state, GraduationRunState::Completed);
    let summary = done.run_summary.as_ref().expect("a run summary");
    assert_eq!(summary.title, "Show an empty state");
    assert_eq!(summary.description, "## Summary\n\nThe panel says nothing is queued.");
    let wire = serde_json::to_value(&done).unwrap();
    assert_eq!(wire["runSummary"]["title"], "Show an empty state");
}

// GRL-FR-ECES, GRD-FR-UUGP: a summary that is absent, blank in a field, or of
// another shape is dropped. The verdict, its refusal count and the run's next
// step do not change.
#[test]
fn a_summary_that_cannot_be_read_is_dropped_and_the_verdict_stands() {
    for (case, summary) in [
        ("a blank title", serde_json::json!({ "title": "  ", "description": "d" })),
        ("a blank description", serde_json::json!({ "title": "t", "description": "\n" })),
        ("a title of two lines", serde_json::json!({ "title": "a\nb", "description": "d" })),
        ("an extra field", serde_json::json!({ "title": "t", "description": "d", "body": "b" })),
        ("text", serde_json::json!("A title")),
        ("null", serde_json::Value::Null),
    ] {
        let fx = Fixture::new();
        let stream = fx.stream("editor");
        let run = fx.enqueue(&stream, "Add the empty state to the panel.");
        let dispatch = ScriptedDispatch::new(vec![
            Turn::work().writing("src/panel.ts", "1\n"),
            ready_with(summary),
        ]);

        let done = fx.drive(&run, dispatch.clone());

        assert_eq!(done.state, GraduationRunState::Completed, "{case}");
        assert_eq!(done.commits.len(), 1, "{case}: the work is committed");
        assert!(done.run_summary.is_none(), "{case}: no run summary");
        assert_eq!(done.checkpoint.verdict_refusals, 0, "{case}: the verdict was read");
        assert_eq!(dispatch.turns_taken(), 2, "{case}: no review was asked again");
    }

    // A `ready` verdict with no summary at all completes the same way.
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let done = fx.drive(&run, ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]));
    assert_eq!(done.state, GraduationRunState::Completed);
    assert!(done.run_summary.is_none());
}

/// A `revise` verdict of one finding of `severity` that carries a run summary.
fn revise_with(severity: &str, summary: serde_json::Value) -> Turn {
    Turn::answering(Answer::RawResult(serde_json::json!({
        "verdict": "revise",
        "rationale": "One thing.",
        "findings": [{ "severity": severity, "description": "d", "correction": "c",
            "affected_files": ["src/panel.ts"] }],
        "summary": summary,
    })))
}

// GRL-FR-TKOD, GRD-FR-UUGP: a run keeps the summary of the verdict that ends its
// loop. An advisory `revise` ends it. The summary of a `revise` that starts a
// pass is discarded, so a last review that gives none leaves none.
#[test]
fn a_run_keeps_the_summary_of_the_verdict_that_ends_its_loop() {
    let summary = |title: &str| serde_json::json!({ "title": title, "description": "d" });
    let work = || Turn::work().writing("src/panel.ts", "1\n");
    let resolved = Turn::answering(Answer::RawResult(serde_json::json!({
        "verdict": "ready",
        "rationale": "It is corrected.",
        "prior_findings": [{ "id": "R1.1", "status": "resolved" }],
        "findings": [],
    })));
    for (case, turns, kept) in [
        (
            "an advisory end",
            vec![work(), revise_with("minor", summary("Advisory"))],
            Some("Advisory"),
        ),
        (
            "a pass, then no summary",
            vec![
                work(),
                revise_with("major", summary("Early")),
                Turn::work().writing("src/panel.ts", "2\n"),
                resolved,
            ],
            None,
        ),
    ] {
        let fx = Fixture::new();
        let stream = fx.stream("editor");
        let run = fx.enqueue(&stream, "Add the empty state to the panel.");

        let done = fx.drive(&run, ScriptedDispatch::new(turns));

        assert_eq!(done.state, GraduationRunState::Completed, "{case}");
        assert_eq!(done.run_summary.as_ref().map(|s| s.title.as_str()), kept, "{case}");
    }
}

// GRD-FR-UUGP: a direct run on the working copy of a stream records the run
// summary. One with no stream records none.
#[test]
fn a_direct_run_records_a_run_summary_only_on_a_stream() {
    for on_stream in [true, false] {
        let fx = Fixture::new();
        let task = fx.committed_task("direct");
        let run = if on_stream {
            let stream = fx.stream("editor");
            fx.direct_in(&stream.worktree(), &stream.branch, Some(&stream), "Add it.", &task)
        } else {
            fx.direct("Add it.", &task)
        };
        let done = fx.drive(
            &run,
            ScriptedDispatch::new(vec![
                Turn::work().writing("src/panel.ts", "1\n"),
                ready_with(serde_json::json!({ "title": "t", "description": "d" })),
            ]),
        );
        assert_eq!(done.state, GraduationRunState::Completed, "stream: {on_stream}");
        assert_eq!(done.run_summary.is_some(), on_stream, "stream: {on_stream}");
    }
}

// GRL-FR-BBYM: the list is read whole or not at all, and a long text is cut.
#[test]
fn a_list_of_behaviors_is_read_whole_or_not_at_all() {
    let entry =
        |behavior: &str, state: &str| serde_json::json!({ "behavior": behavior, "state": state });
    let long = serde_json::json!([{ "behavior": "b".repeat(400), "state": "not_clear",
        "note": "n".repeat(1_200) }, { "behavior": " b ", "state": "confirmed", "note": " " }]);
    let read = BehaviorCheck::read_list(&long).expect("a list");
    assert_eq!((read[0].behavior.len(), read[0].state), (300, BehaviorState::NotClear));
    assert_eq!(read[0].note.as_ref().map(String::len), Some(1_000));
    assert_eq!((read[1].behavior.as_str(), read[1].note.as_deref()), ("b", None));
    for (case, list, entries) in [
        ("no entry", serde_json::json!([]), Some(0)),
        ("the most entries", vec![entry("b", "confirmed"); 100].into(), Some(100)),
        ("too many entries", vec![entry("b", "confirmed"); 101].into(), None),
        ("a blank behavior", vec![entry("b", "confirmed"), entry(" ", "confirmed")].into(), None),
        ("an unknown state", vec![entry("b", "missing")].into(), None),
        ("text", serde_json::json!("all of them"), None),
    ] {
        assert_eq!(BehaviorCheck::read_list(&list).map(|l| l.len()), entries, "{case}");
    }
}

// GRL-FR-BBYM, GRD-FR-NUSG: the behaviors are information. A run whose list is
// not clear, or cannot be read, completes as each other run does, and the record
// keeps the latest list that a review gave.
#[test]
fn the_behaviors_of_a_review_change_nothing_about_its_run() {
    let not_clear = serde_json::json!([{ "behavior": "The text is readable", "state": "not_clear",
        "note": "No test shows it." }]);
    let revise = serde_json::json!([{ "severity": "minor", "description": "d", "correction": "c",
        "affected_files": ["src/panel.ts"] }]);
    for (case, verdict, findings, behaviors, kept) in [
        (
            "nothing is clear",
            "ready",
            serde_json::json!([]),
            not_clear.clone(),
            "The text is readable",
        ),
        (
            "a wrong shape",
            "ready",
            serde_json::json!([]),
            serde_json::json!({ "all": true }),
            "Earlier",
        ),
        ("no entry", "ready", serde_json::json!([]), serde_json::json!([]), "Earlier"),
        ("an advisory end", "revise", revise, not_clear, "The text is readable"),
    ] {
        let fx = Fixture::new();
        let stream = fx.stream("editor");
        let mut run = fx.enqueue(&stream, "Add the empty state to the panel.");
        let earlier = serde_json::json!([{ "behavior": "Earlier", "state": "confirmed" }]);
        run.behaviors = BehaviorCheck::read_list(&earlier).unwrap();
        crate::graduation::save_run(&fx.app, &mut run).unwrap();
        let review = Turn::answering(Answer::RawResult(serde_json::json!({
            "verdict": verdict, "rationale": "r", "findings": findings, "behaviors": behaviors,
        })));
        let dispatch =
            ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), review]);

        let done = fx.drive(&run, dispatch.clone());

        assert_eq!(done.state, GraduationRunState::Completed, "{case}");
        assert_eq!((done.commits.len(), dispatch.turns_taken()), (1, 2), "{case}");
        let found: Vec<&str> = done.behaviors.iter().map(|b| b.behavior.as_str()).collect();
        assert_eq!(found, [kept], "{case}");
        let stored = fx.reload(&run.id);
        assert_eq!(stored.behaviors, done.behaviors, "{case}: the record holds them");
    }
}
