//! What a write does to a project's run order that it cannot read, and to two
//! writes that land at the same time (`GRD-graduation.md` GRD-FR-KYFJ).

use super::*;

/// A fixture whose loop does not start by itself, so nothing is dispatched
/// behind a scenario's back.
fn quiet_fixture() -> Fixture {
    let fx = Fixture::new();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    fx
}

/// The file that holds the project's run order.
fn order_path(fx: &Fixture) -> PathBuf {
    crate::graduation::store_base(&fx.app).expect("a store root").queue_path(&fx.project_key())
}

/// A new run on `stream` that is not saved yet.
fn unsaved_run(fx: &Fixture, stream: &crate::streams::WorkStream, prompt: &str) -> GraduationRun {
    let input = CapturedGraduationInput {
        draft_id: "d1".to_string(),
        draft_name: "editor draft".to_string(),
        prompt: prompt.to_string(),
        prompt_checksum: crate::fs::sha256_bytes(prompt.as_bytes()),
        captured_at: crate::notes::now_rfc3339(),
    };
    crate::graduation::commands::new_run(
        &fx.project_key(),
        stream,
        input,
        StandingWork::default(),
        None,
    )
}

/// The run ids the stored order holds, read strictly.
fn stored_ids(fx: &Fixture) -> Vec<String> {
    let fs = crate::graduation::store_fs(&fx.app).expect("an instance");
    let base = crate::graduation::store_base(&fx.app).expect("a store root");
    crate::graduation::try_read_queue_index(&fs, &base, &fx.project_key())
        .expect("a readable order")
        .runs
        .into_iter()
        .map(|entry| entry.run_id)
        .collect()
}

// GRD-FR-KYFJ: a save over an order that exists and cannot be read is refused,
// and the stored order keeps every byte it had.
#[test]
fn a_save_over_an_unreadable_order_is_refused_and_changes_nothing() {
    let fx = quiet_fixture();
    let stream = fx.stream("editor");
    let first = fx.enqueue(&stream, "first");
    let path = order_path(&fx);
    let corrupt = b"runs = [ this is not toml".to_vec();
    std::fs::write(&path, &corrupt).expect("a corrupt order");

    let mut second = unsaved_run(&fx, &stream, "second");
    let refused = crate::graduation::save_run(&fx.app, &mut second);
    assert!(refused.is_err(), "the save is refused: {refused:?}");
    assert_eq!(std::fs::read(&path).expect("the order"), corrupt, "the order is unchanged");
    let base = crate::graduation::store_base(&fx.app).expect("a store root");
    assert!(std::fs::metadata(base.record(&second.id)).is_err(), "no record is written");

    // A save of a run the order already holds is refused the same way.
    let mut again = fx.reload(&first.id);
    assert!(crate::graduation::save_run(&fx.app, &mut again).is_err());
    assert_eq!(std::fs::read(&path).expect("the order"), corrupt, "the order is unchanged");
}

// GRD-FR-KYFJ: a reorder over an order that cannot be read is refused, and the
// stored order keeps every byte it had. The listing reads the order leniently
// and refuses first, so this covers the command; the strict write path is
// covered by the test below.
#[test]
fn a_reorder_over_an_unreadable_order_is_refused_and_changes_nothing() {
    let fx = quiet_fixture();
    let stream = fx.stream("editor");
    fx.enqueue_for(&stream, "first", "d1");
    let second = fx.enqueue_for(&stream, "second", "d2");
    let path = order_path(&fx);
    let corrupt = b"\x00 not an order".to_vec();
    std::fs::write(&path, &corrupt).expect("a corrupt order");

    let refused = crate::graduation::reorder_graduation_run(
        fx.app.clone(),
        second.id,
        1,
        0,
        Default::default(),
    );
    assert!(refused.is_err(), "the reorder is refused: {refused:?}");
    assert_eq!(std::fs::read(&path).expect("the order"), corrupt, "the order is unchanged");
    let warned = records(
        crate::logging::LogLevel::Warn,
        "graduation read an unreadable run order as empty",
        &fx.project_key(),
    );
    assert!(!warned.is_empty(), "the lenient read records its fallback");
}

// GRD-FR-KYFJ: the strict write path does not run its change over an order it
// cannot read, writes nothing, and records an ERROR.
#[test]
fn a_change_over_an_unreadable_order_does_not_run() {
    let fx = quiet_fixture();
    let stream = fx.stream("editor");
    fx.enqueue(&stream, "first");
    let path = order_path(&fx);
    let corrupt = b"runs = [".to_vec();
    std::fs::write(&path, &corrupt).expect("a corrupt order");

    let fs = crate::graduation::store_fs(&fx.app).expect("an instance");
    let base = crate::graduation::store_base(&fx.app).expect("a store root");
    let mut ran = false;
    let changed = crate::graduation::store::update_queue_index(
        &fx.app,
        &fs,
        &base,
        &fx.project_key(),
        |_| {
            ran = true;
            Ok(())
        },
    );
    assert!(changed.is_err(), "the change is refused");
    assert!(!ran, "the change does not run");
    assert_eq!(std::fs::read(&path).expect("the order"), corrupt, "the order is unchanged");
    let refusal = "graduation refused to change a run order it cannot read";
    assert!(!records(crate::logging::LogLevel::Error, refusal, &fx.project_key()).is_empty());
}

// GRD-FR-KSMB: a refused move is recorded once as a WARN, and the logged save
// adds no ERROR for it.
#[test]
fn a_refused_move_is_not_recorded_as_a_failed_save() {
    let fx = quiet_fixture();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "first");
    let mut rested = fx.reload(&run.id);
    rested.state = GraduationRunState::Failed;
    crate::graduation::save_run(&fx.app, &mut rested).expect("rested");

    let mut stale = fx.reload(&run.id);
    stale.state = GraduationRunState::Working;
    let refused = crate::graduation::save_run_logged(&fx.app, &mut stale, "test::stale");
    let error = refused.expect_err("the move is refused");
    assert!(error.starts_with(crate::graduation::ERR_RUN_STATE_NOT_PERMITTED), "{error}");
    let failed =
        records(crate::logging::LogLevel::Error, "graduation could not save a run", &run.id);
    assert!(failed.is_empty(), "no ERROR for a refused move");
    let warned = records(
        crate::logging::LogLevel::Warn,
        "graduation refused to save a run at rest as agent work",
        &run.id,
    );
    assert_eq!(warned.len(), 1);
}

// GRD-FR-KYFJ: an order that does not exist reads as empty, and the first save
// creates it.
#[test]
fn a_save_with_no_order_creates_the_order() {
    let fx = quiet_fixture();
    let stream = fx.stream("editor");
    let path = order_path(&fx);
    assert!(std::fs::metadata(&path).is_err(), "no order yet");

    let run = fx.enqueue(&stream, "first");
    assert_eq!(stored_ids(&fx), vec![run.id]);
}

// GRD-FR-KYFJ: two saves of one project's order that land at the same time
// both survive, because neither read-modify-write interleaves with the other.
// It cannot fail while the hold stands. Without the hold it fails often, but
// not always, so it finds such a change by chance.
#[test]
fn two_saves_at_the_same_time_both_survive() {
    let fx = quiet_fixture();
    let stream = fx.stream("editor");
    let mut expected = Vec::new();
    for round in 0..16 {
        let runs: Vec<GraduationRun> = (0..2)
            .map(|side| unsaved_run(&fx, &stream, &format!("round {round} side {side}")))
            .collect();
        expected.extend(runs.iter().map(|run| run.id.clone()));
        let start = Arc::new(std::sync::Barrier::new(runs.len()));
        let threads: Vec<_> = runs
            .into_iter()
            .map(|mut run| {
                let app = fx.app.clone();
                let start = Arc::clone(&start);
                std::thread::spawn(move || {
                    start.wait();
                    crate::graduation::save_run(&app, &mut run)
                })
            })
            .collect();
        for thread in threads {
            thread.join().expect("the save returns").expect("the save succeeds");
        }
    }
    let mut stored = stored_ids(&fx);
    stored.sort();
    expected.sort();
    assert_eq!(stored, expected, "every saved run is in the order");
}

/// The records of `level` that the diagnostic buffer holds with `message` and
/// a field equal to `needle`.
fn records(
    level: crate::logging::LogLevel,
    message: &str,
    needle: &str,
) -> Vec<crate::logging::LogRecord> {
    let filter: crate::logging::LogFilter =
        serde_json::from_value(serde_json::json!({ "query": needle })).unwrap();
    crate::logging::BUFFER
        .query(&filter, None, 5000)
        .expect("a page")
        .records
        .into_iter()
        .filter(|r| r.level == level && r.message == message)
        .collect()
}

// GRD-FR-KYFJ: the refused write emits an `ERROR` record, and a save whose
// result the caller drops names the run and the operation in a second one.
#[test]
fn a_refused_save_is_recorded_with_the_run_and_the_operation() {
    let fx = quiet_fixture();
    let stream = fx.stream("editor");
    fx.enqueue(&stream, "first");
    std::fs::write(order_path(&fx), b"runs = [").expect("a corrupt order");

    let mut run = unsaved_run(&fx, &stream, "second");
    let saved = crate::graduation::save_run_logged(&fx.app, &mut run, "test::save");
    assert!(saved.is_err(), "the save is refused");

    use crate::logging::LogLevel;
    let refusal = "graduation refused to change a run order it cannot read";
    assert!(
        !records(LogLevel::Error, refusal, &fx.project_key()).is_empty(),
        "the refusal is an ERROR record"
    );
    let failed = records(LogLevel::Error, "graduation could not save a run", &run.id);
    assert_eq!(failed.len(), 1, "one record names the failed save");
    assert_eq!(failed[0].fields.get("op"), Some(&serde_json::json!("test::save")));
}

// GRD-FR-LGDV: a run whose record is not there is an unknown run, and so is a
// run whose record cannot be read, with its cause recorded as a `WARN`.
#[test]
fn an_unreadable_run_record_is_an_unknown_run_with_its_cause_recorded() {
    let fx = quiet_fixture();
    let stream = fx.stream("editor");
    let absent = crate::graduation::load_run(&fx.app, "g-not-there");
    assert_eq!(absent.err().as_deref(), Some(crate::graduation::ERR_UNKNOWN_RUN));

    let run = fx.enqueue(&stream, "first");
    let base = crate::graduation::store_base(&fx.app).expect("a store root");
    std::fs::write(base.record(&run.id), b"id = ").expect("a corrupt record");
    let unreadable = crate::graduation::load_run(&fx.app, &run.id);
    assert_eq!(unreadable.err().as_deref(), Some(crate::graduation::ERR_UNKNOWN_RUN));
    let warned =
        records(crate::logging::LogLevel::Warn, "graduation could not read a run record", &run.id);
    assert_eq!(warned.len(), 1, "the cause is recorded");
}
