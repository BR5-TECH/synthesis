//! Delegation through the turn engine (DLG-FR-DESG .. DLG-FR-HSNO): the tool of
//! the coordinator, the sub-agent turns, their record, and the ways they end.
//!
//! A turn that has to wait is held by a latch, and a test waits for a state of
//! the record. Nothing here waits on time.

use std::collections::BTreeSet;
use std::sync::atomic::AtomicUsize;

use serde_json::json;

use super::agent_groups::*;
use super::closing_time::{end_time_of, LateApp};
use super::plan_chaining::plan_project;
use super::speech_turns::{end, speak_to};
use super::*;
use crate::delegation::record::{self, DelegatedTaskState, Delegation, TaskFailure};
use crate::delegation::settings::DelegationSettings;
use crate::delegation::{DelegationRun, Delegations};

/// A line of the sub-agent prompt, which no other prompt has.
const SUB_AGENT_MARK: &str = "Another agent gave you one part of a larger piece of work";

/// The call of `delegate_tasks` with one task for each `(agent, title)`.
fn delegate(jobs: &[(&str, &str)]) -> ModelReply {
    let jobs: Vec<_> = jobs
        .iter()
        .map(|(agent, title)| json!({ "agent": agent, "title": title, "brief": format!("BRIEF {title}") }))
        .collect();
    tool_reply("delegate_tasks", json!({ "tasks": jobs }))
}

/// The coordinator `arch` delegates `tasks` on its first call and then answers.
/// `sub` answers each call of a sub-agent.
fn coordinating(
    jobs: &'static [(&'static str, &'static str)],
    sub: impl Fn(&AgentRequest, usize) -> Result<ModelReply, &'static str> + Send + Sync + 'static,
) -> Arc<RoutedSeam> {
    RoutedSeam::replying(move |request, exchange| {
        if request.instructions.contains(SUB_AGENT_MARK) {
            sub(request, exchange)
        } else if exchange <= 1 {
            Ok(delegate(jobs))
        } else {
            Ok(text_reply(said("Merged.")))
        }
    })
}

fn sub_agent_requests(seam: &RoutedSeam) -> Vec<AgentRequest> {
    seam.requests().into_iter().filter(|r| r.instructions.contains(SUB_AGENT_MARK)).collect()
}

/// Dispatch `arch` as an ordinary turn.
fn ask(h: &Harness, thread: &Discussion) -> AgentTurn {
    h.dispatch("arch", ConversationOrigin::of(thread), &thread.comments[0].id).expect("dispatch")
}

fn records(h: &Harness, thread: &Discussion) -> Vec<Delegation> {
    record::list(&h.root(), ConversationOrigin::of(thread).discussion_id())
        .expect("records")
        .records
}

fn states(h: &Harness, thread: &Discussion) -> Vec<DelegatedTaskState> {
    records(h, thread).first().map_or_else(Vec::new, |d| d.tasks.iter().map(|t| t.state).collect())
}

/// Wait until the record shows `want`.
fn wait_for_states(h: &Harness, thread: &Discussion, want: impl Fn(&[DelegatedTaskState]) -> bool) {
    while !want(&states(h, thread)) {
        std::thread::yield_now();
    }
}

fn save_time_limit(h: &Harness, time_limit_secs: u32) {
    h.store()
        .save_delegation_settings(PROJECT_KEY, &DelegationSettings { time_limit_secs })
        .expect("settings");
}

const TWO: &[(&str, &str)] = &[("sec", "Security"), ("ops", "Operations")];

// DLG-FR-AJOE, DLG-FR-BWUU, DLG-FR-RMYI, DLG-FR-NHRS, DLG-FR-OTTI,
// DLG-FR-OAMJ, DLT-FR-JTMX: two sub-agents work from their brief alone, the
// coordinator reads both results, and only the coordinator answers.
#[test]
fn sub_agents_get_a_clean_context_and_the_coordinator_merges_their_results() {
    let seam = coordinating(TWO, |r, exchange| {
        Ok(match (persona_of(r), exchange) {
            ("SEC", 1) => tool_reply("search_notes", json!({ "query": "secret" })),
            // CVL-FR-HMDG: the result of a sub-agent is not checked for diagrams.
            (persona, _) => text_reply(format!(
                "Summary: {persona} done\n\n```mermaid\nflowchart TD\n  A[ --> B\n```"
            )),
        })
    });
    let (h, thread) = group_harness(seam.clone());
    ask(&h, &thread);
    h.settle();

    let subs = sub_agent_requests(&seam);
    assert_eq!(subs.len(), 3, "two sub-agents, one of them with a tool call");
    for request in &subs {
        let tags: Vec<&str> = request.input.iter().map(|s| s.tag.as_str()).collect();
        assert_eq!(tags, ["task_brief"]);
        assert!(request.input[0].body.starts_with("BRIEF "));
        for withheld in ["delegate_tasks", "ask_user_comment", "propose_new_task"] {
            assert!(request.tools.iter().all(|t| t.name.as_str() != withheld), "{withheld}");
        }
    }
    let coordinator = &seam.requests()[0];
    let agents = coordinator.input.iter().find(|s| s.tag == "delegation_agents").expect("cards");
    assert!(agents.body.contains("nickname: sec"), "{}", agents.body);
    assert!(!agents.body.contains("nickname: arch"), "{}", agents.body);
    let last = seam.exchanges().pop().expect("the merging call");
    assert!(last.contains("Summary: SEC done") && last.contains("Summary: OPS done"), "{last}");
    // LWK-FR-CPQH: the coordinator reads what each part took.
    let plain = last.replace('\\', "");
    assert!([2, 1].iter().all(|n| plain.contains(&format!("\"model_calls\":{n}"))), "{plain}");

    let delegation = &records(&h, &thread)[0];
    assert_eq!(delegation.coordinator, "arch");
    assert!(delegation.tasks.iter().all(|t| t.state == DelegatedTaskState::Done));
    let result = delegation.tasks[0].result.as_deref().unwrap_or_default();
    assert!(result.starts_with("Summary: SEC done"), "{result}");
    let call = &delegation.tasks[0].tool_calls[0];
    assert_eq!((call.tool.as_str(), call.state.as_str()), ("search_notes", "done"));
    assert_eq!(call.key_input.as_deref(), Some("secret"));

    let comments = agent_comments(&h);
    assert_eq!(comments.len(), 1, "a sub-agent appends no comment");
    assert_eq!(comments[0].0, "arch");
}

// DLG-FR-KBZH, DLG-FR-FDIF, DLG-FR-MPQO, DLG-FR-OETW, DLG-FR-XQUJ: a sub-agent
// that fails does not stop the others, the coordinator reads which part failed
// and why, the log holds the typed end of each task, and no turn of a sub-agent
// that ended by itself reads as cancelled.
#[test]
fn a_failed_sub_agent_is_named_with_its_reason() {
    const PARTS: &[(&str, &str)] = &[("sec", "Model"), ("ops", "Fine"), ("sec", "Loop")];
    let seam = coordinating(PARTS, |r, _| match r.input[0].body.as_str() {
        "BRIEF Model" => Err("server_error"),
        "BRIEF Loop" => Ok(tool_reply("search_notes", json!({ "query": "again" }))),
        _ => Ok(text_reply("Summary: fine".into())),
    });
    let (h, thread) = group_harness(seam.clone());
    ask(&h, &thread);
    h.settle();
    let delegation = &records(&h, &thread)[0];
    let ends: Vec<_> = delegation.tasks.iter().map(|t| (t.state, t.failure)).collect();
    let failed = |reason| (DelegatedTaskState::Failed, Some(reason));
    assert_eq!(
        ends,
        [
            failed(TaskFailure::ModelFailed),
            (DelegatedTaskState::Done, None),
            // The twelfth reply still asks for a tool, so it has no text.
            failed(TaskFailure::EmptyReply),
        ]
    );
    // DLG-FR-OETW: at most 12 model calls, and the last one runs no tool.
    assert_eq!(delegation.tasks[2].tool_calls.len(), 11);
    let last = seam.exchanges().pop().expect("the merging call");
    assert!(last.contains("model_failed") && last.contains("empty_reply"), "{last}");
    assert_eq!(agent_comments(&h).len(), 1);

    let logged = all_records();
    let of_this = |message: &str| -> Vec<&LogRecord> {
        logged
            .iter()
            .filter(|r| r.message == message && r.fields["delegationId"] == delegation.id.as_str())
            .collect()
    };
    let reasons: Vec<_> = of_this("delegated task ended")
        .iter()
        .map(|r| (r.fields["state"].clone(), r.fields["failure"].clone()))
        .collect();
    assert_eq!(
        reasons,
        [("failed", "model_failed"), ("done", "none"), ("failed", "empty_reply")]
            .map(|(state, failure)| (json!(state), json!(failure)))
    );
    let sub_turns: Vec<_> =
        of_this("sub-agent turn dispatched").iter().map(|r| r.fields["turnId"].clone()).collect();
    assert_eq!(sub_turns.len(), 3);
    let turn_ends: Vec<_> = logged
        .iter()
        .filter(|r| r.message == "agent turn ended" && sub_turns.contains(&r.fields["turnId"]))
        .collect();
    assert_eq!(turn_ends.len(), 3);
    for record in turn_ends {
        assert_ne!(record.fields["state"], "cancelled", "{record:?}");
    }
}

/// A seam where the sub-agent `held` waits for the latch.
fn holding(
    jobs: &'static [(&'static str, &'static str)],
    held: &'static [&'static str],
) -> (Arc<RoutedSeam>, Arc<Latch>) {
    let latch = Arc::new(Latch::default());
    let gate = Arc::clone(&latch);
    let seam = coordinating(jobs, move |r, _| {
        if held.contains(&persona_of(r)) {
            gate.wait();
        }
        Ok(text_reply("Summary: done".into()))
    });
    (seam, latch)
}

/// The live run of the one delegation of `thread`, and its record.
fn live_run(h: &Harness, thread: &Discussion) -> (Arc<DelegationRun>, Delegation) {
    let delegation = records(h, thread).remove(0);
    let run = h.app.state::<Delegations>().get(&delegation.id).expect("a live run");
    (run, delegation)
}

/// How the sub-agent turn of `task_id` ended, where it did.
fn turn_end(h: &Harness, run: &DelegationRun, job_id: &str) -> Option<AgentTurnState> {
    h.turns().terminated(&run.turn_of(job_id).expect("a turn")).map(|t| t.state)
}

/// Wait until the sub-agent turn of `task_id` reads cancelled.
fn wait_for_cancelled_turn(h: &Harness, run: &DelegationRun, job_id: &str) {
    while turn_end(h, run, job_id) != Some(AgentTurnState::Cancelled) {
        std::thread::yield_now();
    }
}

// DLG-FR-KWYI, DLG-FR-PQVP: one cancelled task stops alone, its late reply does
// not count, and the coordinator goes on.
#[test]
fn a_cancelled_task_stays_cancelled_and_the_turn_goes_on() {
    let (seam, latch) = holding(TWO, &["SEC", "OPS"]);
    let (h, thread) = group_harness(seam.clone());
    ask(&h, &thread);
    wait_for_states(&h, &thread, |s| {
        s == [DelegatedTaskState::Working, DelegatedTaskState::Working]
    });
    let (run, delegation) = live_run(&h, &thread);
    run.end(&delegation.tasks[0].id, DelegatedTaskState::Cancelled, None, None);
    wait_for_cancelled_turn(&h, &run, &delegation.tasks[0].id);
    assert_eq!(turn_end(&h, &run, &delegation.tasks[1].id), None);
    latch.open();
    h.settle();
    assert_eq!(states(&h, &thread), [DelegatedTaskState::Cancelled, DelegatedTaskState::Done]);
    assert_eq!(records(&h, &thread)[0].tasks[0].result, None);
    assert_eq!(agent_comments(&h).len(), 1);
}

// DLG-FR-VFWW, DLG-FR-PIGN: a cancel of the turn cancels every task that is not
// ended, and a close of the project interrupts it. Both stop the sub-agents.
#[test]
fn a_cancel_of_the_turn_and_a_project_close_stop_the_sub_agents() {
    for (closes, want) in
        [(false, DelegatedTaskState::Cancelled), (true, DelegatedTaskState::Interrupted)]
    {
        let (seam, latch) = holding(TWO, &["SEC", "OPS"]);
        let (h, thread) = group_harness(seam);
        let turn = ask(&h, &thread);
        wait_for_states(&h, &thread, |s| {
            s == [DelegatedTaskState::Working, DelegatedTaskState::Working]
        });
        let (run, delegation) = live_run(&h, &thread);
        let app = h.app.handle().clone();
        if closes {
            cancel_all_turns(&app, &h.turns(), &h.progress());
        } else {
            cancel_impl(&app, &h.turns(), &h.progress(), &turn.id).expect("cancel");
        }
        wait_for_states(&h, &thread, |s| s == [want, want]);
        for job in &delegation.tasks {
            wait_for_cancelled_turn(&h, &run, &job.id);
        }
        latch.open();
        h.settle();
        assert!(agent_comments(&h).is_empty());
    }
}

// DLG-FR-XQUJ: no log record of delegation holds a task title, a brief, a
// result, or the key input of a sub-agent call. The buffer read here is the one
// delegation and the turns report into.
#[test]
fn no_log_record_holds_task_text_or_a_result() {
    const PARTS: &[(&str, &str)] = &[("sec", "TITLE-ALPHA"), ("ops", "TITLE-BETA")];
    let seam = coordinating(PARTS, |_, exchange| {
        Ok(match exchange {
            1 => tool_reply("search_notes", json!({ "query": "QUERY-GAMMA" })),
            _ => text_reply("RESULT-DELTA".into()),
        })
    });
    let (h, thread) = group_harness(seam);
    ask(&h, &thread);
    h.settle();
    assert_eq!(states(&h, &thread), [DelegatedTaskState::Done; 2]);
    let logged = serde_json::to_string(&all_records()).expect("records");
    assert!(logged.contains("delegated task ended"));
    for text in ["TITLE-ALPHA", "TITLE-BETA", "QUERY-GAMMA", "RESULT-DELTA"] {
        assert!(!logged.contains(text), "a log record holds {text}");
    }
}

// DLG-FR-VAXG, DLT-FR-NTOI: five sub-agents of the project work at one time. Two
// discussions that delegate three tasks each leave the sixth in the queue until one
// of the others ends.
#[test]
fn a_sixth_task_waits_in_the_queue() {
    const THREE: &[(&str, &str)] = &[("sec", "1"), ("sec", "2"), ("sec", "3")];
    let (seam, latch) = holding(THREE, &["SEC"]);
    let (h, first) = group_harness(seam);
    let second = h.seed_artifact_thread("other.md", "Another source.");
    let all = || [states(&h, &first), states(&h, &second)].concat();
    let count = |s: &[DelegatedTaskState], state| s.iter().filter(|x| **x == state).count();
    ask(&h, &first);
    ask(&h, &second);
    let queued = |s: &[DelegatedTaskState]| {
        count(s, DelegatedTaskState::Working) == 5 && count(s, DelegatedTaskState::Queued) == 1
    };
    while !queued(&all()) {
        std::thread::yield_now();
    }
    // DLG-FR-UWZI: the sixth task has not started, so it takes the new limit.
    save_time_limit(&h, 0);
    latch.open();
    h.settle();
    assert_eq!(count(&all(), DelegatedTaskState::Done), 5);
    assert_eq!(count(&all(), DelegatedTaskState::Failed), 1);
}

// DLG-FR-UWZI, DLG-FR-GIZG: the stored time limit bounds a task. A limit of no
// seconds is past as soon as the task starts to work.
#[test]
fn a_task_past_its_time_limit_fails_as_timed_out() {
    let seam = coordinating(TWO, |_, _| Ok(text_reply("Summary: too late".into())));
    let (h, thread) = group_harness(seam.clone());
    save_time_limit(&h, 0);
    ask(&h, &thread);
    h.settle();
    for job in &records(&h, &thread)[0].tasks {
        assert_eq!(
            (job.state, job.failure),
            (DelegatedTaskState::Failed, Some(TaskFailure::TimedOut))
        );
    }
    let last = seam.exchanges().pop().expect("the merging call");
    assert!(last.contains("timed_out"), "{last}");
}

// DLG-FR-GIZG, CVL-FR-OOOL: a sub-agent that gathered something when its time ends
// reports it, and the coordinator reads it. The model of the test ends the time.
#[test]
fn a_sub_agent_reports_what_it_has_when_its_time_ends() {
    let app = LateApp::default();
    let late = Arc::clone(&app);
    let seam = coordinating(&[("sec", "Security")], move |_, exchange| {
        if exchange > 1 {
            return Ok(text_reply("Summary: one source.".into()));
        }
        end_time_of(&late, "sec");
        Ok(tool_reply("search_notes", json!({ "query": "secret" })))
    });
    let (h, thread) = group_harness(seam.clone());
    app.set(h.app.handle().clone()).expect("one application");
    ask(&h, &thread);
    h.settle();
    let task = &records(&h, &thread)[0].tasks[0];
    assert_eq!((task.state, task.failure), (DelegatedTaskState::Done, None));
    let last = seam.exchanges().pop().expect("the merging call");
    assert!(last.contains("Summary: one source."), "{last}");
    // CVL-FR-YLCI, CVL-FR-CMKS: it has no tool that contributes, so it is told that none runs.
    let told = |line: &str| seam.exchanges().iter().any(|exchange| exchange.contains(line));
    assert!(told(TIME_OVER_TEXT_LINE) && !told(TIME_OVER_LINE));
}

// DLG-FR-DJSK, DLG-FR-TBQN, DLG-FR-IBEU, DLG-FR-OBSL, DLT-FR-BMAJ, AGC-FR-JFBZ:
// with no other ready agent there is no card section, and the agent gives a task
// to a copy of itself, which gets its brief and the skill that the task names.
#[test]
fn a_single_agent_delegates_to_a_copy_of_itself() {
    let job = |skill: &str| json!({ "title": "Part", "brief": "BRIEF Part", "skill": skill });
    let seam = RoutedSeam::replying(move |request, exchange| {
        Ok(if request.instructions.contains(SUB_AGENT_MARK) {
            text_reply("The part.".into())
        } else if exchange <= 1 {
            tool_reply("delegate_tasks", json!({ "tasks": [job("builtin:nothing")] }))
        } else if exchange <= 3 {
            tool_reply("delegate_tasks", json!({ "tasks": [job("builtin:mermaid/SKILL.md")] }))
        } else {
            text_reply(said("Merged."))
        })
    });
    let h = Harness::with_patient_seam(Box::new(seam.clone()));
    h.mount();
    h.create_agent("arch", "ARCH-PERSONA");
    let thread = h.seed_artifact_thread("spec.md", "Some artifact source here.");
    ask(&h, &thread);
    h.settle();
    let request = &seam.requests()[0];
    assert!(request.tools.iter().any(|t| t.name.as_str() == "delegate_tasks"));
    assert!(request.input.iter().all(|s| s.tag != "delegation_agents"));
    assert!(request.instructions.contains("## Delegation"));
    let last = seam.exchanges().pop().expect("the merging call");
    assert!(last.contains("No skill that you can load has the path `builtin:nothing`"), "{last}");
    assert!(last.contains("The part."), "{last}");
    let copies = sub_agent_requests(&seam);
    assert_eq!(copies.len(), 1, "the refused call starts no task");
    assert!(copies[0].instructions.contains("ARCH-PERSONA"));
    assert_eq!(tags_of(&copies[0].input), ["task_brief", "skill"]);
    assert_eq!(copies[0].input[0].body, "BRIEF Part");
    assert!(copies[0].input[1].body.contains("Mermaid"));
    assert_eq!(records(&h, &thread)[0].tasks[0].agent, "arch");
    let estimate = estimate_impl(
        &h.app.handle().clone(),
        Roots::same(&h.root()),
        PROJECT_KEY,
        thread.target.clone(),
        Some(&thread.id),
        Some(&agent_id_of(&h, "arch")),
    );
    assert_eq!(
        estimate.split.instructions,
        instruction_tokens(&request.instructions, &request.tools) + skill_index_tokens(request)
    );
}

// DLG-FR-DESG: a Meta turn can delegate, and its advisors cannot.
#[test]
fn a_meta_turn_can_delegate_and_an_advisor_cannot() {
    let seam = RoutedSeam::replying(|r, exchange| {
        Ok(meta_asks_advisors(r, exchange, "Any risk?", text_reply(said("Done."))))
    });
    let (h, thread) = group_harness(seam.clone());
    switch(&h, true, 60);
    dispatch_group(&h, &["arch"], &thread).expect("dispatch");
    h.settle();
    let can_delegate =
        |r: &AgentRequest| r.tools.iter().any(|t| t.name.as_str() == "delegate_tasks");
    for request in seam.requests() {
        assert_eq!(can_delegate(&request), !request.instructions.contains(ADVISOR_MARK));
    }
    assert!(seam.requests().iter().any(|r| r.instructions.contains(ADVISOR_MARK)));
}

pub(super) fn agent_id_of(h: &Harness, nickname: &str) -> String {
    agents::list_project_agents_impl(&h.store(), PROJECT_KEY, &h.root())
        .expect("roster")
        .into_iter()
        .find(|p| p.agent.nickname == nickname)
        .expect("the agent")
        .agent
        .id
}

/// Wait until the turn shows the call of `delegate_tasks` as active.
fn wait_for_call(h: &Harness, turn_id: &str) {
    loop {
        let calling = h.turns().in_flight(None).into_iter().any(|t| {
            t.id == turn_id && t.active_tool_calls.iter().any(|c| c.tool == "delegate_tasks")
        });
        if calling {
            return;
        }
        std::thread::yield_now();
    }
}

// DLG-FR-QSPW, DLG-FR-HBVN: a call made while the speech is open makes no record
// and no sub-agent. A comment ends the speech, and the call starts no task: the
// model reads the message and calls again. A speech with no comment cancels the
// turn, and no task ever starts.
#[test]
fn a_call_in_an_open_speech_waits_for_the_comment() {
    for posts in [true, false] {
        let calls = AtomicUsize::new(0);
        let seam = RoutedSeam::replying(move |request, _| {
            Ok(if request.instructions.contains(SUB_AGENT_MARK) {
                text_reply("Summary: done".into())
            } else if calls.fetch_add(1, Ordering::SeqCst) < 2 {
                delegate(TWO)
            } else {
                text_reply(said("Merged."))
            })
        });
        let (h, thread) = group_harness(seam.clone());
        let origin = ConversationOrigin::of(&thread);
        let turn = speak_to(&h, "arch", &origin, "sp-1", "Check the design.").expect("turn");
        wait_for_call(&h, &turn.id);
        assert!(records(&h, &thread).is_empty());
        assert!(sub_agent_requests(&seam).is_empty());

        end(&h, "sp-1", posts.then_some(thread.comments[0].id.as_str()));
        h.settle();
        if posts {
            // The one record is of the second call, which read the message.
            assert_eq!(records(&h, &thread).len(), 1);
            assert_eq!(sub_agent_requests(&seam).len(), 2);
            assert!(seam.exchanges()[1].contains("full message"), "{}", seam.exchanges()[1]);
        } else {
            assert!(records(&h, &thread).is_empty());
            assert!(sub_agent_requests(&seam).is_empty());
            assert!(agent_comments(&h).is_empty());
        }
    }
}

// DLG-FR-RWCA: the deletion of a note or of a task removes the delegation
// records of its discussions, and none is written again.
#[test]
fn the_deletion_of_a_note_or_a_task_removes_its_delegation_records() {
    let h = Harness::new(Vec::new());
    let root = h.root();
    let (note_id, note) =
        seed_note_discussion(&h, crate::notes::NoteScope::Project, "a note", "opening");
    let task = crate::tasks::create_task_at_root(&root, Some("Ontology")).expect("draft");
    let task_thread = seed_task_thread(&h, &task.task.id, &task.file);
    let record_of = |discussion_id: &str| Delegation {
        id: format!("d-{discussion_id}"),
        discussion_id: discussion_id.to_string(),
        turn_id: "turn-1".into(),
        coordinator: "arch".into(),
        created_at: "2026-01-01T00:00:00Z".into(),
        tasks: Vec::new(),
    };
    let whole_task = crate::comments::open_discussion_unchecked(
        &root,
        &DiscussionTarget::Task { task_id: task.task.id.clone() },
        None,
        "shall we?".into(),
        Vec::new(),
        &human("ada"),
        "2026-01-01T00:02:00Z",
    )
    .expect("the task discussion");
    let records = [note.discussion_id(), &task_thread.id, &whole_task.id].map(record_of);
    for delegation in &records {
        record::save(&root, delegation).expect("saved");
    }

    crate::notes::delete_note_in(&root, &root, &note_id).expect("the note");
    crate::tasks::delete_task_impl(&root, &root, &task.task.id).expect("the task");
    for delegation in &records {
        assert_eq!(record::load(&root, &delegation.id), Ok(None), "{}", delegation.id);
        assert!(record::save(&root, delegation).is_err(), "{}", delegation.id);
    }
}

// AGC-FR-JFBZ, DLG-FR-DKCH, DLG-FR-TBQN: the estimate carries the rules, the
// tool definition, and the agent cards of a delegating turn.
#[test]
fn the_estimate_carries_what_delegation_adds_to_a_turn() {
    let seam = RoutedSeam::replying(|_, _| Ok(text_reply(said("Alone."))));
    let (h, thread) = group_harness(seam.clone());
    let agent_id = agent_id_of(&h, "arch");
    let estimate = |discussion_id: Option<&str>| {
        estimate_impl(
            &h.app.handle().clone(),
            Roots::same(&h.root()),
            PROJECT_KEY,
            thread.target.clone(),
            discussion_id,
            Some(&agent_id),
        )
    };
    let with_thread = estimate(Some(&thread.id));
    let without_thread = estimate(None);
    ask(&h, &thread);
    h.settle();
    let request = &seam.requests()[0];
    assert_eq!(
        with_thread.split.instructions,
        instruction_tokens(&request.instructions, &request.tools) + skill_index_tokens(request)
    );
    let cards: Vec<_> =
        request.input.iter().filter(|s| s.tag == "delegation_agents").cloned().collect();
    assert_eq!(cards.len(), 1);
    // With no discussion, the cards are the whole of this part.
    assert_eq!(without_thread.split.history, split_of_sections(0, &cards).history);
}

// DLG-FR-BUIU, DLG-FR-LTNE: each tool of a delegating turn, on every origin and
// with the plan tools and the OpenSpec tools attached, stands in exactly one of
// the two lists of a sub-agent. MCP tools stand in neither.
#[test]
fn every_tool_of_a_delegating_turn_is_given_or_withheld() {
    use crate::comments::FactorySurface;
    use crate::openspec::tests::{env, FakeProbe, FakeRunner, CLI};

    let h = plan_project(Vec::new());
    let root = h.root();
    std::fs::create_dir_all(root.path().join("openspec")).expect("dirs");
    std::fs::write(root.path().join("openspec/config.yaml"), "schema: spec-driven\n")
        .expect("config");
    let seam = crate::openspec::OpenSpec::new(
        Arc::new(FakeRunner::default().json("--version", "1.17.0\n")),
        Arc::new(FakeProbe::default().with_executable(CLI)),
        env(),
    );
    seam.cli_state(&crate::openspec::tests::Silent, crate::openspec::tests::buffer());
    h.app.manage(seam);
    // TKS-FR-MDLO: the ticket search is a tool only while it is on.
    let tickets = crate::ticket_search::TicketSearch::new(false);
    let store_dir = tempfile::TempDir::new().unwrap();
    let dir = crate::fs::RootFs::for_root(store_dir.path());
    let mounted = crate::ticket_search::Mounted { key: "p".into(), dir };
    tickets.mount(|| Some((mounted, true))).unwrap();
    h.app.manage(tickets);

    let id = || "x".to_string();
    let mut targets = vec![
        DiscussionTarget::Task { task_id: id() },
        DiscussionTarget::Artifact { artifact_id: "spec.md".into() },
        DiscussionTarget::Note { note_id: id() },
        DiscussionTarget::Map,
        DiscussionTarget::Change { stream_id: id(), change: "add-auth".into() },
        DiscussionTarget::Document { document_id: id() },
    ];
    targets.extend(
        FactorySurface::ALL
            .into_iter()
            .map(|surface| DiscussionTarget::Factory { surface, subject: None }),
    );
    let handle = h.app.handle().clone();
    let unset = Arc::new(AtomicBool::new(false));
    // MEM-FR-EZGH: the default agent, because no other one has `recall`.
    let folder = tempfile::TempDir::new().unwrap();
    let in_memory = crate::agent_memory::StoreChoice::InMemory;
    h.app.manage(crate::agent_memory::MemoryHost::for_test(in_memory, folder.path()));
    let author = Participant::Agent {
        agent_id: agents::DEFAULT_AGENT_ID.into(),
        handle: "Gerald".into(),
        model: None,
        title: None,
    };
    // The tools that a turn gets besides its set.
    let mut offered: BTreeSet<String> = [
        "ask_advisors".to_string(),
        "delegate_tasks".to_string(),
        "delegate_to_remote_agents".to_string(),
    ]
    .into();
    // MRT-FR-YTMG: and the ones that change the memory, which the dispatch adds.
    offered.extend(crate::tools::memory_tools::WRITING.map(str::to_string));
    for target in targets {
        let origin =
            ConversationOrigin { discussion_id: "d".into(), target, fragment_target: None };
        let tools = conversation_tools(
            &handle,
            "session",
            Roots::same(&root),
            &origin,
            &author,
            ContributionFlags {
                asked: &unset,
                asked_questions: &unset,
                proposed: &unset,
                plan_card: &Arc::default(),
                cause: None,
                images: Some(&Arc::default()),
                by_person: true,
            },
            DocumentBudget::default_window(),
            &crate::skills::SkillFilter::for_agent(Vec::<String>::new(), Vec::<String>::new()),
        );
        offered.extend(tools.iter().map(|t| t.definition().name.to_string()));
    }
    offered.retain(|name| !name.starts_with(crate::mcp::tool::NAME_PREFIX));
    for name in &offered {
        let given = SUB_AGENT_TOOLS.contains(&name.as_str());
        let withheld = WITHHELD_FROM_SUB_AGENTS.contains(&name.as_str());
        assert!(given != withheld, "{name}: given {given}, withheld {withheld}");
    }
    // Each listed name is offered somewhere, so the sets above are complete.
    for name in SUB_AGENT_TOOLS.iter().chain(&WITHHELD_FROM_SUB_AGENTS) {
        assert!(offered.contains(*name), "{name} is offered to no turn");
    }
}
