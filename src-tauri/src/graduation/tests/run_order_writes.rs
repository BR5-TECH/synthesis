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

    // A save of a run the order already holds is refused the same way.
    let mut again = fx.reload(&first.id);
    assert!(crate::graduation::save_run(&fx.app, &mut again).is_err());
    assert_eq!(std::fs::read(&path).expect("the order"), corrupt, "the order is unchanged");
}

// GRD-FR-KYFJ: a reorder over an order that cannot be read is refused, and the
// stored order keeps every byte it had.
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
