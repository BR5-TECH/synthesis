//! The staged change of a command and the delivery order of the steering
//! log (`RST-run-steering.md` RST-FR-VYNG, RST-FR-ADRQ, RST-FR-TIYN).

use super::*;

fn entry(id: &str, mode: &str, state: &str) -> SteeringEntry {
    SteeringEntry {
        id: id.into(),
        text: format!("text {id}"),
        mode: mode.into(),
        by: SteeringSender::Author,
        state: state.into(),
        turn_kind: "work".into(),
        pass: 1,
        submitted_at: "2026-12-18T10:00:00.000Z".into(),
        delivered_at: None,
        delivery_seq: None,
    }
}

fn ids(entries: &[&SteeringEntry]) -> Vec<String> {
    entries.iter().map(|e| e.id.clone()).collect()
}

// RST-FR-ADRQ: the delivery order is the delivery sequence and not the
// clock. An `interrupt` entry that overtakes an earlier `after_step` entry
// in the same millisecond comes first. An entry of an earlier version, with
// no sequence, comes before them, in the order of its delivery time.
#[test]
fn the_delivery_order_does_not_depend_on_the_clock() {
    let mut log = RunLog::new(vec![
        entry("a1", "after_step", STATE_QUEUED),
        entry("i1", "interrupt", STATE_QUEUED),
    ]);
    let first = move_queued(&mut log, "i1", STATE_DELIVERED).unwrap().unwrap();
    let second = move_queued(&mut log, "a1", STATE_DELIVERED).unwrap().unwrap();
    assert_eq!((first.delivery_seq, second.delivery_seq), (Some(1), Some(2)));
    let same_millisecond = Some("2026-12-18T10:00:05.000Z".to_string());
    for e in &mut log.entries {
        e.delivered_at = same_millisecond.clone();
    }
    let mut old = entry("o1", "after_step", STATE_DELIVERED);
    old.delivered_at = Some("2026-12-18T09:00:00.000Z".into());
    let mut run = GraduationRun::new_for_test("g1", "d1", "2026-12-18T10:00:00Z");
    run.steering = log.entries.clone();
    run.steering.push(old);
    assert_eq!(ids(&delivered_in_order(&run)), ["o1", "i1", "a1"]);

    // RST-FR-ADRQ: the sequence is part of the record, and a record of an
    // earlier version reads with none.
    let json = serde_json::to_value(&run.steering[0]).unwrap();
    assert_eq!(json["deliverySeq"], 2);
    let mut earlier = json.clone();
    earlier.as_object_mut().unwrap().remove("deliverySeq");
    let read: SteeringEntry = serde_json::from_value(earlier).unwrap();
    assert_eq!(read.delivery_seq, None);
}

// RST-FR-VYNG, RST-FR-TIYN: a staged change is in the log that a save
// writes, and the executor does not take it or wake for it. A durable change
// goes into the log; a change whose save failed leaves the log as it was.
#[test]
fn a_staged_change_is_saved_but_not_taken() {
    let run_id = format!("staged-{}", crate::notes::new_note_id());
    let mut run = GraduationRun::new_for_test(&run_id, "d1", "2026-12-18T10:00:00Z");
    run.steering = vec![entry("i0", "interrupt", STATE_QUEUED)];

    // A withdrawal of `i0` and a new `i1`, both staged.
    stage(&run, SteeringEntry { state: STATE_WITHDRAWN.into(), ..entry("i0", "interrupt", "") });
    stage(&run, entry("i1", "interrupt", STATE_QUEUED));
    {
        let held = logs();
        let log = held.get(&run_id).unwrap();
        let states: Vec<(String, String)> =
            log.view().into_iter().map(|e| (e.id, e.state)).collect();
        assert_eq!(
            states,
            [("i0".to_string(), "withdrawn".to_string()), ("i1".into(), "queued".into())]
        );
        assert_eq!(next_queued(log, true), None, "nothing staged is taken");
        assert!(!log.interrupt_waits(), "nothing staged ends a wait");
    }

    // The save of the withdrawal failed: `i0` stays queued and takeable.
    assert!(settle(&run_id, "i0", false).is_none());
    // The save of the new entry landed: `i1` is in the log.
    let settled = settle(&run_id, "i1", true).expect("the settled entry");
    assert_eq!(settled.state, STATE_QUEUED);
    {
        let held = logs();
        let log = held.get(&run_id).unwrap();
        assert!(log.staged.is_empty());
        assert_eq!(next_queued(log, false).as_deref(), Some("i0"));
        assert!(log.interrupt_waits());
        let states: Vec<&str> = log.entries.iter().map(|e| e.state.as_str()).collect();
        assert_eq!(states, ["queued", "queued"]);
    }
    logs().remove(&run_id);
}

// RST-FR-WQFY, RST-FR-TIYN: the withdrawal is checked and staged in one
// step. A staged withdrawal is not taken, and a second one is `not_queued`.
// A delivered entry is `not_queued`, and an unknown one `not_found`.
#[test]
fn a_withdrawal_is_checked_and_staged_in_one_step() {
    let run_id = format!("withdraw-{}", crate::notes::new_note_id());
    let mut run = GraduationRun::new_for_test(&run_id, "d1", "2026-12-18T10:00:00Z");
    run.steering =
        vec![entry("i1", "interrupt", STATE_QUEUED), entry("d1", "interrupt", STATE_DELIVERED)];
    let staged = stage_withdrawal(&run, "i1").expect("staged");
    assert_eq!(staged.state, STATE_WITHDRAWN);
    assert_eq!(next_queued(logs().get(&run_id).unwrap(), true), None, "not taken");
    assert_eq!(stage_withdrawal(&run, "i1").unwrap_err().0, ERR_NOT_QUEUED);
    assert_eq!(stage_withdrawal(&run, "d1").unwrap_err().0, ERR_NOT_QUEUED);
    assert_eq!(stage_withdrawal(&run, "x1").unwrap_err().0, ERR_STEERING_NOT_FOUND);
    logs().remove(&run_id);
}
