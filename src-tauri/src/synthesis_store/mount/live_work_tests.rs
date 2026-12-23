//! What blocks the migration as `run_active`, and what a branch rename does to
//! the records of runs and streams.

use std::sync::{Arc, Mutex};

use tauri::{Listener, Manager};

use super::tests::{open, world_to_adopt, Opened};
use super::*;
use crate::graduation::{
    self, CapturedGraduationInput, DirectTarget, GraduationRun, GraduationRunState, PrSummaryData,
    StandingWork,
};
use crate::streams::StreamState;
use crate::synthesis_store::migration::tests::legacy_world;
use crate::synthesis_store::tests::World;

/// The project of `world`, with a run store and a stream store of its own.
fn open_with_runs(world: &World) -> Opened {
    let opened = open(world);
    let app = &opened.app;
    app.manage(crate::fs::FsAccessState::default());
    app.state::<crate::fs::FsAccessState>()
        .install_for_worktree_and(&world.repo_path, &world.base)
        .expect("file instance");
    app.manage(StreamState::rooted_at(world.base.clone()));
    app.manage(GraduationState::rooted_at(world.base.clone()));
    opened.project().set_anchor(world.repo_path.to_string_lossy().into_owned());
    opened
}

fn store_run(opened: &Opened, mut run: GraduationRun, state: GraduationRunState) -> String {
    run.state = state;
    run.dispatched = state != GraduationRunState::Queued;
    graduation::save_run(opened.app.handle(), &mut run).expect("the run is stored");
    run.id
}

fn plain_run(opened: &Opened, target: Option<DirectTarget>) -> GraduationRun {
    graduation::build_run(
        &opened.project().slot_key(),
        String::new(),
        String::new(),
        target,
        CapturedGraduationInput::default(),
        StandingWork::Keep,
        None,
    )
}

fn pr_summary_run(opened: &Opened, head: &str) -> GraduationRun {
    let mut run = plain_run(opened, None);
    run.pr_summary = Some(PrSummaryData {
        name: graduation::pr_summary_title(head),
        head: head.into(),
        base: "main".into(),
        mode: Default::default(),
        head_tip: None,
        merge_base: None,
        inputs: Vec::new(),
        result: None,
    });
    run
}

fn legacy_branch_stands(world: &World) -> bool {
    migration::has_legacy_refs(&world.repo())
}

fn claim_a_run(app: &tauri::AppHandle<tauri::test::MockRuntime>) -> bool {
    let limit = crate::project_settings::GraduationConcurrency::limited(1);
    app.state::<GraduationState>().claim("w1", "g1", false, limit, Default::default())
}

fn release_the_run(app: &tauri::AppHandle<tauri::test::MockRuntime>) {
    app.state::<GraduationState>().release("w1");
}

// SBM-FR-CWBS, SBM-FR-WEXC: no stored state blocks the move. The failed run that
// wrote the text of a pull request is the one that an author met.
#[test]
fn stored_runs_with_no_loop_do_not_block_the_migration() {
    use GraduationRunState as S;
    let world = legacy_world();
    let opened = open_with_runs(&world);
    let summary = pr_summary_run(&opened, "main");
    store_run(&opened, summary, S::Failed);
    for state in [
        S::Queued,
        S::Working,
        S::Waiting,
        S::AwaitingAuthor,
        S::Blocked,
        S::Interrupted,
        S::Failed,
    ] {
        let run = plain_run(&opened, None);
        store_run(&opened, run, state);
    }

    opened.mount(&world);
    opened.stop();

    let status = opened.status().migration;
    assert_eq!((status.state, status.blocker), (MigrationPhase::Done, None));
}

// SBM-FR-CWBS, SBM-FR-RPHN, SBM-FR-VKTD: live work blocks the move and the
// adoption, no branch is renamed, the record names the work, and the next try
// runs when the work ended.
#[test]
fn live_work_blocks_the_move_and_the_adoption_until_it_ends() {
    for (world, ended) in
        [(legacy_world(), MigrationPhase::Done), (world_to_adopt(), MigrationPhase::Adopted)]
    {
        let opened = open_with_runs(&world);
        assert!(claim_a_run(opened.app.handle()));

        opened.mount(&world);

        let blocker = opened.status().migration.blocker.expect("blocked");
        assert_eq!(blocker.code, migration::RUN_ACTIVE, "{ended:?}");
        assert!(legacy_branch_stands(&world), "{ended:?}: no branch is renamed");
        let filter = serde_json::from_value(serde_json::json!({ "query": "run_active" })).unwrap();
        let records = logging::BUFFER.query(&filter, None, 5000).unwrap().records;
        let last = records.last().expect("a record of the blocker");
        assert_eq!(last.level, logging::LogLevel::Warn);
        assert_eq!(last.fields.get("run_id"), Some(&serde_json::json!("g1")));

        release_the_run(opened.app.handle());
        opened.mount(&world);
        opened.stop();
        assert_eq!(opened.status().migration.state, ended);
        assert!(!legacy_branch_stands(&world));
    }
}

// SBM-FR-NCWY: the check reads the work inside the hold, so a run that starts
// after the migration announced itself is seen.
#[test]
fn a_run_that_starts_just_before_the_check_blocks_the_migration() {
    let world = legacy_world();
    let opened = open_with_runs(&world);
    let handle = opened.app.handle().clone();
    opened.app.listen_any(crate::synthesis_store::STATUS_CHANGED, move |_| {
        // The later events find the run claimed already.
        claim_a_run(&handle);
    });

    opened.mount(&world);

    let blocker = opened.status().migration.blocker.expect("blocked");
    assert_eq!(blocker.code, migration::RUN_ACTIVE);
    assert!(legacy_branch_stands(&world));
}

// SBM-FR-PMZL, SBM-FR-NZVI, SBM-FR-NCWY: the records of runs at rest and of
// streams take the new branch name, and no run can start meanwhile.
#[test]
fn the_records_of_runs_and_streams_take_the_new_branch_names() {
    const OLD: &str = "synthesis/stream/feature";
    const NEW: &str = "synthesis-work/stream/feature";
    let world = legacy_world();
    let opened = open_with_runs(&world);
    let app = opened.app.handle().clone();
    let checkout = world.base.join("checkout");
    let repo = world.repo();
    let branch = repo.find_reference(&format!("refs/heads/{OLD}")).unwrap();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&branch));
    repo.worktree("checkout", &checkout, Some(&options)).unwrap();
    let target = DirectTarget {
        worktree_path: checkout.to_string_lossy().into_owned(),
        worktree_name: "checkout".into(),
        branch: OLD.into(),
    };
    let direct = plain_run(&opened, Some(target));
    let direct = store_run(&opened, direct, GraduationRunState::Interrupted);
    let summary = pr_summary_run(&opened, OLD);
    let summary = store_run(&opened, summary, GraduationRunState::Failed);
    let stream = crate::streams::create_work_stream(
        app.clone(),
        "upper".into(),
        Some(OLD.into()),
        None,
        Default::default(),
    )
    .expect("a stream that starts from the old branch");
    // The run records are announced inside the hold, so the listener sees it.
    let held = Arc::new(Mutex::new(Vec::new()));
    let (seen, handle) = (held.clone(), app.clone());
    app.listen_any(graduation::GRADUATION_QUEUE_CHANGED, move |_| {
        seen.lock().unwrap().push(handle.state::<GraduationState>().is_held_still());
    });

    opened.mount(&world);
    opened.stop();

    assert_eq!(opened.status().migration.state, MigrationPhase::Done);
    assert_eq!(held.lock().unwrap().first(), Some(&true), "no run can start during the rename");
    assert!(!app.state::<GraduationState>().is_held_still(), "the hold ended");
    let checked_out = git2::Repository::open(&checkout).unwrap();
    assert_eq!(checked_out.head().unwrap().shorthand().ok(), Some(NEW));
    let direct = graduation::load_run(&app, &direct).unwrap();
    assert_eq!(direct.direct_target.unwrap().branch, NEW, "the pinned branch is checked out");
    let stream = crate::streams::stream_by_id(&app, &stream.id).unwrap();
    assert_eq!(stream.base_branch, NEW);
    // The order names the queue of the summary run by its head.
    let summary = graduation::load_run(&app, &summary).unwrap();
    assert_eq!(summary.queue_key(), graduation::pr_queue_key(NEW));
    let (fs, base) = (graduation::store_fs(&app).unwrap(), graduation::store_base(&app).unwrap());
    let index = graduation::read_queue_index(&fs, &base, &opened.project().slot_key());
    let entry = index.runs.iter().find(|entry| entry.run_id == summary.id).unwrap();
    assert_eq!(entry.queue_key(), summary.queue_key());
}
