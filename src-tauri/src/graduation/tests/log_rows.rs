//! The rows, the outline and the detail of a run's log, through the commands
//! (`GRS-graduation-run-log-storage.md` GRS-FR-DZFW through GRS-FR-XLMB).

use super::*;

use crate::graduation::logs::outline::GraduationLogOutline;
use crate::graduation::logs::row_read::{GraduationCallDetail, GraduationLogRowPage};
use crate::graduation::logs::{self, GraduationLogCursor, GraduationLogProducer};
use crate::graduation::logs::{GraduationActivitySink, GraduationLogStream};
use crate::tools::agent_exec::descriptor::call::{
    CallDetail, CallEvent, CallFacts, CallOutcome, CutText,
};
use crate::tools::agent_exec::{DurableActivity, DurableOutputSink};
use serde_json::json;

/// A run of which one turn has written its log, at rest in `working`, pass 1.
struct Logged {
    fx: Fixture,
    run: GraduationRun,
    sink: GraduationActivitySink<tauri::test::MockRuntime>,
}

/// What one read of rows asks for.
#[derive(Default)]
struct Ask<'a> {
    after: Option<u64>,
    before: Option<u64>,
    limit: Option<u32>,
    query: Option<&'a str>,
    filter: Option<&'a str>,
    protocol: bool,
    parent: Option<u64>,
}

impl Logged {
    fn new() -> Self {
        let fx = Fixture::new();
        let stream = fx.stream("editor");
        let mut run = fx.enqueue(&stream, "Write the panel.");
        run.state = GraduationRunState::Working;
        crate::graduation::runs::save_run(&fx.app, &mut run).expect("the run");
        let sink = GraduationActivitySink::new(&fx.app, &run, GraduationLogProducer::WorkTurn);
        Self { fx, run, sink }
    }

    fn write(&self, activity: DurableActivity) {
        self.sink
            .record(DurableActivity {
                record_id: crate::notes::new_note_id(),
                at: crate::notes::now_rfc3339(),
                channel: if activity.channel.is_empty() { "stdout" } else { activity.channel },
                turn: "t1".into(),
                ..activity
            })
            .expect("the record is durable");
    }

    fn say(&self, kind: &'static str, summary: &str) {
        self.write(DurableActivity { kind, summary: summary.into(), ..Default::default() });
    }

    fn start(&self, id: &str, title: &str) {
        self.write(DurableActivity {
            kind: "tool_call",
            summary: format!("Bash({id})"),
            call: Some(CallFacts {
                tool: Some("Bash".into()),
                title: Some(title.into()),
                target: Some(format!("run {id}")),
                ..CallFacts::new(id, CallEvent::Started)
            }),
            detail: Some(CallDetail {
                input: Some(CutText::of(&format!("run {id} --all"))),
                ..CallDetail::default()
            }),
            ..Default::default()
        });
    }

    /// Save the run in another state.
    fn rest(&mut self, state: GraduationRunState) {
        self.run = crate::graduation::runs::load_run(&self.fx.app, &self.run.id).expect("the run");
        if self.run.state == state {
            return;
        }
        self.run.state = state;
        crate::graduation::runs::save_run(&self.fx.app, &mut self.run).expect("the run");
    }

    fn end(&self, id: &str, outcome: CallOutcome, output: &str) {
        self.write(DurableActivity {
            kind: "tool_result",
            summary: "← done".into(),
            call: Some(CallFacts {
                outcome: Some(outcome),
                ..CallFacts::new(id, CallEvent::Ended)
            }),
            detail: Some(CallDetail { output: Some(CutText::of(output)), ..CallDetail::default() }),
            ..Default::default()
        });
    }

    fn try_rows(&self, ask: Ask<'_>) -> Result<GraduationLogRowPage, String> {
        let cursor = |direction: &str, sequence| GraduationLogCursor {
            run_id: self.run.id.clone(),
            stream: GraduationLogStream::Activity,
            direction: direction.into(),
            sequence,
        };
        crate::graduation::read_graduation_log_rows(
            self.fx.app.clone(),
            self.run.id.clone(),
            "working".into(),
            json!({ "kind": "pass", "pass": 1 }),
            ask.after.map(|at| cursor("after", at)).or(ask.before.map(|at| cursor("before", at))),
            ask.limit,
            ask.query.map(str::to_string),
            ask.filter.unwrap_or("all").into(),
            ask.protocol,
            ask.parent,
            Default::default(),
        )
    }

    fn rows(&self, ask: Ask<'_>) -> GraduationLogRowPage {
        self.try_rows(ask).expect("a page")
    }

    fn outline(&self) -> GraduationLogOutline {
        crate::graduation::read_graduation_log_outline(
            self.fx.app.clone(),
            self.run.id.clone(),
            "working".into(),
            json!({ "kind": "pass", "pass": 1 }),
            Default::default(),
        )
        .expect("an outline")
    }

    fn detail(&self, sequence: u64) -> Result<GraduationCallDetail, String> {
        crate::graduation::read_graduation_call_detail(
            self.fx.app.clone(),
            self.run.id.clone(),
            "working".into(),
            json!({ "kind": "pass", "pass": 1 }),
            sequence,
            Default::default(),
        )
    }

    fn detail_file(&self) -> std::path::PathBuf {
        logs::paths_for(&self.fx.app, &self.run.id).expect("the paths").detail()
    }
}

fn sequences(page: &GraduationLogRowPage) -> Vec<u64> {
    page.rows.iter().map(|row| row.sequence).collect()
}

/// GRS-FR-DZFW, GRS-FR-ENAT: a page counts rows and not records, and a reader
/// that follows gets the row of a call again when it ends.
#[test]
fn a_call_is_one_row_that_changes_when_it_ends() {
    let log = Logged::new();
    log.say("message", "Testing.");
    log.start("a", "Run the tests");
    let page = log.rows(Ask::default());
    assert_eq!((sequences(&page), page.matched_total, page.next_after), (vec![1, 2], 2, 2));
    assert_eq!(page.rows[1].call.as_ref().expect("a call").outcome, "running");

    log.end("a", CallOutcome::Failed, "FAIL");
    log.say("message", "It failed.");
    let grown = log.rows(Ask { after: Some(page.next_after), ..Ask::default() });
    assert_eq!(sequences(&grown), [2, 4]);
    assert_eq!(grown.rows[0].call.as_ref().expect("a call").outcome, "failed");
    assert_eq!((grown.matched_total, grown.next_after), (3, 4));
    assert!(log.rows(Ask { after: Some(4), ..Ask::default() }).rows.is_empty());
}

/// GRS-FR-ENAT, GRS-FR-OWDT: pages reach the whole scope in both directions,
/// and an `after` page that is full names where the next one starts.
#[test]
fn the_pages_of_rows_reach_the_whole_scope() {
    let log = Logged::new();
    for at in 1..=5 {
        log.say("message", &format!("m{at}"));
    }
    let newest = log.rows(Ask { limit: Some(2), ..Ask::default() });
    assert_eq!((sequences(&newest), newest.oldest_reached), (vec![4, 5], false));
    let older = newest.older_cursor.expect("an older page").sequence;
    let middle = log.rows(Ask { before: Some(older), limit: Some(2), ..Ask::default() });
    assert_eq!(sequences(&middle), [2, 3]);
    let older = middle.older_cursor.expect("an older page").sequence;
    let first = log.rows(Ask { before: Some(older), limit: Some(2), ..Ask::default() });
    assert_eq!((sequences(&first), first.oldest_reached), (vec![1], true));
    assert_eq!(first.older_cursor, None);

    let part = log.rows(Ask { after: Some(1), limit: Some(2), ..Ask::default() });
    assert_eq!((sequences(&part), part.next_after), (vec![2, 3], 3));
}

/// GRS-FR-YFXO, GRS-FR-CKGK, GRS-FR-VIUD: the filters and the search read the
/// whole scope, count rows, and match what a row shows.
#[test]
fn the_filters_and_the_search_read_what_a_row_shows() {
    let log = Logged::new();
    log.say("message", "Checking the Timeout.");
    log.start("a", "Run the tests");
    log.end("a", CallOutcome::Failed, "needle in the output");
    log.start("b", "Lint");
    log.end("b", CallOutcome::Ok, "");
    log.say("error", "The service timeout.");
    log.say("diagnostic", "system · task_started");
    log.write(DurableActivity {
        kind: "diagnostic",
        channel: "stderr",
        summary: "warning: timeout".into(),
        ..Default::default()
    });
    let of = |filter| sequences(&log.rows(Ask { filter: Some(filter), ..Ask::default() }));
    assert_eq!(of("all"), [1, 2, 4, 6], "protocol events are left out");
    assert_eq!(of("messages"), [1]);
    assert_eq!(of("calls"), [2, 4]);
    assert_eq!(of("problems"), [2, 6]);
    let shown = log.rows(Ask { protocol: true, ..Ask::default() });
    assert_eq!(sequences(&shown), [1, 2, 4, 6, 7, 8]);

    let search = |query, filter| log.rows(Ask { query: Some(query), filter, ..Ask::default() });
    let found = search("TIMEOUT", None);
    assert_eq!((sequences(&found), found.search.as_str()), (vec![1, 6, 8], "matched"));
    assert_eq!(sequences(&search("timeout", Some("problems"))), [6]);
    assert_eq!(sequences(&search("run the tests", None)), [2]);
    assert_eq!(sequences(&search("run b", None)), [4], "the target");
    let none = search("needle", None);
    assert_eq!((none.search.as_str(), none.status.as_str()), ("search_no_match", "available"));

    assert!(log
        .try_rows(Ask { filter: Some("odd"), ..Ask::default() })
        .unwrap_err()
        .starts_with("unknown_filter"));
}

/// GRS-FR-BZBG: the rows of a subagent are read through its call, and a search
/// finds them with the call they belong to.
#[test]
fn the_rows_of_a_subagent_are_read_through_its_call() {
    let log = Logged::new();
    log.start("agent", "Read the module");
    log.write(DurableActivity {
        kind: "message",
        summary: "Inside.".into(),
        parent_call_id: Some("agent".into()),
        ..Default::default()
    });
    let page = log.rows(Ask::default());
    assert_eq!(sequences(&page), [1]);
    assert_eq!(page.rows[0].call.as_ref().expect("a call").child_count, 1);
    assert_eq!(sequences(&log.rows(Ask { parent: Some(1), ..Ask::default() })), [2]);
    let found = log.rows(Ask { query: Some("inside"), ..Ask::default() });
    let parent = found.rows[0].parent.as_ref().expect("the call it belongs to");
    assert_eq!((parent.sequence, parent.label.as_str()), (1, "Read the module"));
}

/// GRS-FR-CVXF: a call runs only while a turn of the phase and the pass of the
/// scope runs. A proof turn writes its records in the phase of the work.
#[test]
fn a_call_runs_only_while_a_turn_of_its_scope_runs() {
    use GraduationRunState::*;
    let outcome = |log: &Logged| {
        let page = log.rows(Ask::default());
        assert_eq!(log.outline().live, page.rows[0].call.as_ref().unwrap().outcome == "running");
        page.rows[0].call.as_ref().expect("a call").outcome
    };
    for (state, expected) in [
        (Working, "running"),
        (Proving, "running"),
        (Reviewing, "no_result"),
        (Interrupted, "no_result"),
        (AwaitingAuthor, "no_result"),
    ] {
        let mut log = Logged::new();
        log.start("a", "Run the tests");
        if state == Proving {
            // A run gives its proof after its review (GRD-FR-KSMB).
            log.rest(Reviewing);
        }
        log.rest(state);
        assert_eq!(outcome(&log), expected, "{state:?}");
    }
    // The run works on its next pass.
    let mut log = Logged::new();
    log.start("a", "Run the tests");
    let bad =
        |log: &Logged| log.rows(Ask { filter: Some("problems"), ..Ask::default() }).matched_total;
    assert_eq!(bad(&log), 0);
    log.run.checkpoint.pass = 2;
    crate::graduation::runs::save_run(&log.fx.app, &mut log.run).expect("the run");
    assert_eq!((outcome(&log), bad(&log)), ("no_result", 1));
}

/// GRS-FR-CVXF: a turn that belongs to no pass runs only while the run does
/// agent work.
#[test]
fn a_run_level_call_of_a_run_that_rests_has_no_result() {
    let mut log = Logged::new();
    log.sink = GraduationActivitySink::new(
        &log.fx.app,
        &log.run,
        GraduationLogProducer::SemanticMergeTurn,
    );
    log.start("a", "Reconcile");
    let outcome = |log: &Logged| {
        crate::graduation::read_graduation_log_outline(
            log.fx.app.clone(),
            log.run.id.clone(),
            "done".into(),
            json!({ "kind": "run_level" }),
            Default::default(),
        )
        .expect("an outline")
        .spans[0]
            .outcome
    };
    assert_eq!(outcome(&log), "running");
    log.rest(GraduationRunState::Interrupted);
    assert_eq!(outcome(&log), "no_result");
}

/// GRS-FR-ENAT: a page of changes that is full starts with the earliest one,
/// and one record that changes several rows never splits them.
#[test]
fn a_full_page_of_changes_leaves_no_row_out() {
    let log = Logged::new();
    for id in ["a", "b", "c"] {
        log.start(id, id);
    }
    log.write(DurableActivity {
        kind: "finished",
        channel: "executor",
        summary: "completed".into(),
        ..Default::default()
    });
    let page = log.rows(Ask { after: Some(3), limit: Some(1), ..Ask::default() });
    assert_eq!((sequences(&page), page.next_after), (vec![1, 2, 3, 4], 4));
}

/// GRS-FR-UEIL: a cursor of another run, another stream or an odd direction is
/// refused.
#[test]
fn a_cursor_of_another_scope_is_refused() {
    let log = Logged::new();
    let own = GraduationLogCursor {
        run_id: log.run.id.clone(),
        stream: GraduationLogStream::Activity,
        direction: "before".into(),
        sequence: 1,
    };
    for cursor in [
        GraduationLogCursor { run_id: "other".into(), ..own.clone() },
        GraduationLogCursor { stream: GraduationLogStream::Structured, ..own.clone() },
        GraduationLogCursor { direction: "sideways".into(), ..own },
    ] {
        let refused = crate::graduation::read_graduation_log_rows(
            log.fx.app.clone(),
            log.run.id.clone(),
            "working".into(),
            json!({ "kind": "pass", "pass": 1 }),
            Some(cursor),
            None,
            None,
            "all".into(),
            false,
            None,
            Default::default(),
        );
        assert_eq!(refused.unwrap_err(), "cursor_not_for_this_scope");
    }
}

/// GRS-FR-EYNU, GRS-FR-KYWE: a damaged stream reads as unavailable in both
/// reads, and the run keeps the damage it met.
#[test]
fn a_damaged_stream_is_unavailable_and_noted() {
    let log = Logged::new();
    log.say("message", "one");
    assert_eq!(log.rows(Ask::default()).status, "available");
    let path =
        logs::paths_for(&log.fx.app, &log.run.id).unwrap().stream(GraduationLogStream::Activity);
    let whole = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("not json\n{whole}")).unwrap();
    let page = log.rows(Ask::default());
    assert_eq!((page.status.as_str(), page.rows.len()), ("unavailable", 0));
    assert!(page.failure.is_some());
    assert_eq!(log.outline().status, "unavailable");
    let run = crate::graduation::runs::load_run(&log.fx.app, &log.run.id).expect("the run");
    assert!(run.logs.last_read_failure.is_some());
}

/// GRS-FR-NBJD: a dropped step stands after the steps whose rows began before
/// its own. A step that holds no row says nothing of the order.
#[test]
fn a_dropped_step_stands_where_its_rows_do() {
    let log = Logged::new();
    let plan = |steps: &[(&str, &str)]| {
        let steps: Vec<_> = steps
            .iter()
            .map(|(title, status)| {
                json!({ "title": title, "status": status, "since": crate::notes::now_rfc3339(), "items": [] })
            })
            .collect();
        let line = json!({ "event": "milestones", "schema": 2, "revision": 1,
                           "plan_change": null, "milestones": steps, "now": null });
        log.say("milestone", &line.to_string());
    };
    plan(&[("A", "skipped"), ("B", "in_progress"), ("X", "pending"), ("C", "pending")]);
    log.say("message", "of B");
    plan(&[("A", "skipped"), ("B", "done"), ("X", "in_progress"), ("C", "pending")]);
    log.say("message", "of X");
    plan(&[("A", "skipped"), ("B", "done"), ("C", "pending")]);
    let titles: Vec<_> =
        log.outline().steps.into_iter().map(|step| step.title.unwrap_or_default()).collect();
    assert_eq!(titles, ["A", "B", "X", "C"]);
}

/// GRS-FR-MOSR, GRS-FR-YFXO: the calls of a subagent and those of the protocol
/// have no span, and the filters read the rows of a subagent too.
#[test]
fn the_calls_of_a_subagent_and_of_the_protocol_have_no_span() {
    let log = Logged::new();
    log.start("agent", "Read the module");
    let inside = |kind, id: &str, facts: CallFacts| {
        log.write(DurableActivity {
            kind,
            summary: id.into(),
            parent_call_id: Some("agent".into()),
            call: Some(facts),
            ..Default::default()
        })
    };
    let started = |id: &str| CallFacts {
        tool: Some("Bash".into()),
        ..CallFacts::new(id, CallEvent::Started)
    };
    inside("tool_call", "in", started("in"));
    inside(
        "tool_result",
        "in",
        CallFacts { outcome: Some(CallOutcome::Failed), ..CallFacts::new("in", CallEvent::Ended) },
    );
    log.write(DurableActivity {
        kind: "tool_call",
        summary: "ToolSearch".into(),
        call: Some(CallFacts { protocol: true, ..started("search") }),
        ..Default::default()
    });
    let outline = log.outline();
    let spans: Vec<_> = outline.spans.iter().map(|span| span.sequence).collect();
    assert_eq!((spans, outline.protocol_count), (vec![1], 1));
    for filter in ["calls", "problems"] {
        let found = sequences(&log.rows(Ask { filter: Some(filter), ..Ask::default() }));
        assert!(found.contains(&2), "{filter} reads the subagent too");
    }
}

/// GRS-FR-MOSR, GRS-FR-NBJD, GRS-FR-WJIA: the outline holds the steps in plan
/// order, one span for each call, and the count of the protocol events. A plan
/// that is longer than a summary line stays whole.
#[test]
fn the_outline_holds_the_steps_the_calls_and_the_protocol_events() {
    let log = Logged::new();
    let plan = |steps: &[(&str, &str)]| {
        let since = crate::notes::now_rfc3339();
        let steps: Vec<_> = steps
            .iter()
            .map(|(title, status)| json!({ "title": title, "status": status, "since": since, "items": [] }))
            .collect();
        let line = json!({ "event": "milestones", "schema": 2, "revision": 1,
                           "plan_change": null, "milestones": steps, "now": null });
        assert!(line.to_string().len() > 300, "longer than a summary line");
        log.say("milestone", &line.to_string());
    };
    log.say("message", "Looking.");
    plan(&[
        ("Read the code of the panel", "in_progress"),
        ("Drop me", "pending"),
        ("Write it", "pending"),
        ("Run the checks", "pending"),
    ]);
    log.start("a", "Read");
    log.end("a", CallOutcome::Ok, "");
    plan(&[
        ("Read the code of the panel", "done"),
        ("Drop me", "in_progress"),
        ("Write it", "pending"),
        ("Run the checks", "pending"),
    ]);
    log.say("message", "In the step that goes.");
    plan(&[
        ("Read the code of the panel", "done"),
        ("Write it", "in_progress"),
        ("Run the checks", "pending"),
        ("Close it", "pending"),
    ]);
    log.say("diagnostic", "system · task_started");
    log.start("b", "Edit");

    let outline = log.outline();
    let steps: Vec<_> = outline
        .steps
        .iter()
        .map(|s| (s.title.as_deref().unwrap_or("-"), s.status, s.call_count, s.first_sequence))
        .collect();
    assert_eq!(
        steps,
        [
            ("-", "done", 0, Some(1)),
            ("Read the code of the panel", "done", 1, Some(3)),
            ("Drop me", "dropped", 0, Some(6)),
            ("Write it", "in_progress", 1, Some(9)),
            ("Run the checks", "pending", 0, None),
            ("Close it", "pending", 0, None),
        ]
    );
    assert!(outline.steps[3].active_since.is_some());
    let spans: Vec<_> = outline.spans.iter().map(|s| (s.sequence, s.outcome)).collect();
    assert_eq!(spans, [(3, "ok"), (9, "running")]);
    assert_eq!((outline.protocol_count, outline.latest_sequence), (1, 9));
    assert!(outline.started_at.is_some() && outline.ended_at.is_some());
}

/// GRS-FR-XSRH, GRS-FR-XLMB: the detail stands in its own file, and is read for
/// one call.
#[test]
fn the_detail_of_a_call_is_read_from_its_own_file() {
    let log = Logged::new();
    log.start("a", "One");
    log.start("b", "Two");
    log.end("b", CallOutcome::Ok, "out b");
    log.end("a", CallOutcome::Failed, "out a\nFAIL");
    let detail = log.detail(1).expect("a detail");
    assert_eq!(detail.state, "kept");
    assert_eq!(detail.input.expect("an input").text, "run a --all");
    assert_eq!(detail.output.expect("an output").text, "out a\nFAIL");
    assert_eq!(log.detail(2).expect("a detail").output.expect("an output").text, "out b");
    // A line that belongs to another record is not taken for this one's.
    let kept = std::fs::read(log.detail_file()).expect("the file");
    let other = String::from_utf8_lossy(&kept).replace("\"record_id\":\"", "\"record_id\":\"~");
    std::fs::write(log.detail_file(), &other.as_bytes()[..kept.len()]).expect("the file");
    assert_eq!(log.detail(1).expect("a detail").state, "not_kept");
    std::fs::write(log.detail_file(), kept).expect("the file");
    let stream = std::fs::read_to_string(
        logs::paths_for(&log.fx.app, &log.run.id).unwrap().stream(GraduationLogStream::Activity),
    )
    .expect("the stream");
    assert!(!stream.contains("FAIL"), "the stream holds no output");

    assert_eq!(log.detail(3).unwrap_err(), "unknown_call", "the end of a call is no call");
    std::fs::remove_file(log.detail_file()).expect("the file");
    let lost = log.detail(1).expect("a detail");
    assert_eq!((lost.state.as_str(), lost.output), ("not_kept", None));
}

/// GRS-FR-VSYG: a detail that cannot be written stops nothing, and the row says
/// that it was not kept.
#[test]
fn a_detail_that_cannot_be_written_stops_nothing() {
    let log = Logged::new();
    std::fs::create_dir_all(log.detail_file()).expect("a directory in its place");
    log.start("a", "One");
    log.end("a", CallOutcome::Ok, "out");
    let page = log.rows(Ask::default());
    let call = page.rows[0].call.as_ref().expect("a call");
    assert_eq!((call.outcome, call.detail), ("ok", "not_kept"));
    let run = crate::graduation::runs::load_run(&log.fx.app, &log.run.id).expect("the run");
    assert!(run.logs.persistence.is_healthy());
}

/// GRS contract surface: a refusal names what it was given.
#[test]
fn the_reads_of_rows_refuse_what_they_do_not_hold() {
    let log = Logged::new();
    let outline = |run: &str, phase: &str, pass| {
        crate::graduation::read_graduation_log_outline(
            log.fx.app.clone(),
            run.into(),
            phase.into(),
            pass,
            Default::default(),
        )
    };
    let pass = json!({ "kind": "pass", "pass": 1 });
    assert_eq!(outline(&log.run.id, "odd", pass.clone()).unwrap_err(), "unknown_phase: odd");
    assert_eq!(outline(&log.run.id, "working", json!({})).unwrap_err(), "unknown_scope");
    assert_eq!(
        outline("none", "working", pass.clone()).unwrap_err(),
        crate::graduation::ERR_UNKNOWN_RUN
    );
    let empty = outline(&log.run.id, "working", pass).expect("an empty outline");
    assert_eq!((empty.status.as_str(), empty.steps.len()), ("empty", 0));
}
