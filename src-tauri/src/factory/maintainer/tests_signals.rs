//! MNT-FR-RXTK to MNT-FR-FFOX: the signal table, each threshold from both
//! sides.

use super::model::{Signal, SignalKind, SignalSubject};
use super::signals::{
    find, quiet_keys, Facts, LiveFacts, ReviewedPass, RunFacts, Stopped, StuckFacts,
};

const MINUTE: u64 = 60_000;

fn run() -> RunFacts {
    RunFacts {
        run_id: "g1".into(),
        item_id: "t1".into(),
        state: "working".into(),
        pass: 1,
        open: true,
        ..RunFacts::default()
    }
}

fn of(run: RunFacts) -> Facts {
    Facts { runs: vec![run], ..Facts::default() }
}

fn idle(ms: u64) -> Facts {
    let live = LiveFacts { still_since: 1_000, idle_ms: ms, ..Default::default() };
    of(RunFacts { live: Some(live), ..run() })
}

fn failing(times: usize, command: &str) -> Facts {
    let failed_commands = vec![command.to_string(); times];
    of(RunFacts { live: Some(LiveFacts { failed_commands, ..Default::default() }), ..run() })
}

fn reviewed(findings: &[(bool, usize)]) -> Facts {
    let reviews = findings
        .iter()
        .enumerate()
        .map(|(at, (revise, findings))| ReviewedPass {
            pass: at as u32 + 1,
            revise: *revise,
            findings: *findings,
        })
        .collect();
    of(RunFacts { reviews, ..run() })
}

fn spent(tokens: u64, finished: &[u64]) -> Facts {
    Facts { finished_tokens: finished.to_vec(), ..of(RunFacts { tokens, ..run() }) }
}

fn stopped(run_id: &str, cause: &str) -> RunFacts {
    let stopped = Stopped { cause: cause.into(), mark: "m1".into() };
    RunFacts { run_id: run_id.into(), stopped: Some(stopped), ..run() }
}

fn merged(work_left: bool) -> Facts {
    Facts { merged: vec!["t0".into()], work_left, ..Facts::default() }
}

fn kinds(found: &[Signal]) -> Vec<SignalKind> {
    found.iter().map(|s| s.kind).collect()
}

// MNT-FR-RXTK, MNT contract surface: each kind stands from its threshold on, and
// not before it.
#[test]
fn each_signal_stands_from_its_threshold_on() {
    use SignalKind as K;
    let rows: Vec<(&str, Facts, Vec<K>)> = vec![
        ("a run that works", of(run()), vec![]),
        ("idle under 15 minutes", idle(15 * MINUTE - 1), vec![]),
        ("idle for 15 minutes", idle(15 * MINUTE), vec![K::NoProgress]),
        ("idle for 45 minutes", idle(45 * MINUTE), vec![K::NoProgress, K::NoProgress]),
        ("three equal failures", failing(3, "pnpm test"), vec![]),
        ("four equal failures", failing(4, "pnpm test"), vec![K::RepeatedFailure]),
        ("failures with no command", failing(4, ""), vec![]),
        ("two reviews", reviewed(&[(true, 3), (true, 3)]), vec![]),
        ("fewer findings", reviewed(&[(true, 3), (true, 4), (true, 2)]), vec![]),
        (
            "as many findings",
            reviewed(&[(true, 3), (true, 1), (true, 3)]),
            vec![K::ReviewNotConverging],
        ),
        ("a ready review", reviewed(&[(true, 3), (true, 3), (false, 3)]), vec![]),
        ("three times the middle", spent(300, &[100; 5]), vec![]),
        ("more than that", spent(301, &[1, 100, 100, 100, 900]), vec![K::HighSpend]),
        ("too few runs to compare", spent(301, &[100; 4]), vec![]),
        ("a stopped run", of(stopped("g1", "agent_exited")), vec![K::RunStopped]),
        ("a merge with work left", merged(true), vec![K::ItemMerged]),
        ("a merge with no work left", merged(false), vec![]),
    ];
    for (name, facts, expected) in rows {
        assert_eq!(kinds(&find(&facts)), expected, "{name}");
    }
}

// MNT contract surface: a signal has one key for as long as its facts stand, and
// another one where they changed.
#[test]
fn a_key_changes_only_with_what_it_stands_for() {
    let keys = |facts: &Facts| find(facts).into_iter().map(|s| s.key).collect::<Vec<_>>();
    assert_eq!(keys(&idle(16 * MINUTE)), keys(&idle(30 * MINUTE)), "the same stall");
    assert_eq!(keys(&idle(45 * MINUTE))[0], keys(&idle(16 * MINUTE))[0]);
    let mut later = idle(16 * MINUTE);
    later.runs[0].live.as_mut().unwrap().still_since = 2_000;
    assert_ne!(keys(&later), keys(&idle(16 * MINUTE)), "another step came between");
    assert_eq!(keys(&failing(4, "a")), keys(&failing(9, "a")));
    assert_ne!(keys(&failing(4, "a")), keys(&failing(4, "b")));
    assert_eq!(keys(&spent(301, &[100; 5])), keys(&spent(900, &[100; 5])));
    let mut again = stopped("g1", "agent_exited");
    again.stopped.as_mut().unwrap().mark = "m2".into();
    assert_ne!(keys(&of(again)), keys(&of(stopped("g1", "agent_exited"))), "after a Continue");
}

// MNT contract surface `same_cause`, MNT-FR-UAHW: two runs with one cause give a
// signal of the floor beside the signal of each run. Two causes give none.
#[test]
fn two_runs_with_one_cause_give_a_signal_of_the_floor() {
    let two = |a: &str, b: &str| Facts {
        runs: vec![stopped("g1", a), stopped("g2", b)],
        ..Facts::default()
    };
    let same = find(&two("launch_failed", "launch_failed"));
    assert_eq!(
        kinds(&same),
        [SignalKind::RunStopped, SignalKind::RunStopped, SignalKind::SameCause]
    );
    assert_eq!(same[0].subject, SignalSubject::Run { run_id: "g1".into(), stopped: true });
    assert_eq!(same[2].subject, SignalSubject::Floor);
    assert_eq!(find(&two("launch_failed", "agent_exited")).len(), 2);
}

// MNT contract surface `item_stuck`: items that wait for one blocker give one
// signal.
#[test]
fn one_blocker_gives_one_signal() {
    let stuck = |item: &str| StuckFacts {
        item_id: item.into(),
        root: "t9".into(),
        root_state: "not approved".into(),
    };
    let facts = Facts { stuck: vec![stuck("T1"), stuck("T2")], ..Facts::default() };
    assert_eq!(kinds(&find(&facts)), [SignalKind::ItemStuck]);
}

// MNT-FR-JDKX: a merge with no work left is no signal, and its key is kept, so it
// is none later either.
#[test]
fn a_merge_with_no_work_left_is_quiet() {
    assert_eq!(quiet_keys(&merged(false)), ["merged:t0"]);
    assert!(quiet_keys(&merged(true)).is_empty());
}

// MNT-FR-CHEN, MNT-FR-NROY: a signal never holds the command that failed.
#[test]
fn a_signal_holds_no_command() {
    let found = find(&failing(4, "curl https://example.com/SECRET"));
    let text = serde_json::to_string(&found).unwrap();
    assert!(!text.contains("SECRET"), "{text}");
}
