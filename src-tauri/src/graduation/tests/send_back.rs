//! Send-back runs: a correction of a completed run with the text of the author
//! (`GRD-graduation.md` GRD-FR-VKEN, GRD-FR-JYQT, GRD-FR-BWZO, GRD-FR-RHXD,
//! GRD-FR-UPGC).

use super::change_runs::CHANGE;
use super::*;
use crate::graduation::{start_send_back_run, RunOpenSpec, PHASE_APPLY, PHASE_REWORK};

/// A run of `draft` on the stream, which ended in `state` with one commit, so
/// the draft is `graduated`.
fn ended(
    fx: &Fixture,
    stream: &crate::streams::WorkStream,
    draft: &str,
    state: GraduationRunState,
) -> GraduationRun {
    let mut run = fx.enqueue(stream, "Add the empty state.");
    run.input.draft_id = draft.to_string();
    run.state = state;
    run.commits = vec!["c1".into()];
    crate::graduation::save_run(&fx.app, &mut run).expect("a saved run");
    run
}

fn restart(fx: &Fixture, run_id: &str) -> Result<GraduationRun, String> {
    crate::graduation::restart_graduation_run(
        fx.app.clone(),
        run_id.to_string(),
        "another-stream".into(),
        StandingWork::Commit,
        Some("not read".into()),
        Default::default(),
    )
}

// GRD-FR-VKEN, GRD-FR-RHXD, GRD-FR-UPGC: the correction runs on the stream of
// the completed run over its prompt and the text, although that run keeps the
// draft `graduated`. A second one is refused while the first is not terminal. A
// restart keeps the text, the stream, and the link, and reads no argument.
#[test]
fn a_correction_carries_the_text_and_so_does_its_restart() {
    let fx = Fixture::new();
    fx.allow_execution();
    let stream = fx.stream("editor");
    let draft = fx.draft("empty state");
    let done = ended(&fx, &stream, &draft, GraduationRunState::Completed);
    fx.hold_stream(&stream.id);
    assert!(crate::graduation::require_unlocked_draft(&fx.app, &draft).is_err());

    let run = start_send_back_run(&fx.app, &done.id, "  The label is wrong.\n").expect("a run");
    assert_eq!(run.stream_id, stream.id);
    assert_eq!(run.standing_work, StandingWork::Keep);
    assert_eq!(run.target_branch.as_deref(), Some(stream.base_branch.as_str()));
    assert_eq!(run.sent_back_from_run_id.as_deref(), Some(done.id.as_str()));
    assert_eq!(run.input.draft_id, draft);
    let prompt = &run.input.prompt;
    assert!(prompt.starts_with("Add the empty state.\n\n# Sent back by the author\n"));
    assert!(prompt.ends_with("\n\nThe label is wrong.\n"));
    assert_eq!(run.input.prompt_checksum, crate::fs::sha256_bytes(prompt.as_bytes()));

    let again = start_send_back_run(&fx.app, &done.id, "Another text").unwrap_err();
    assert_eq!(again, crate::graduation::ERR_DRAFT_LOCKED);

    let mut discarded = fx.reload(&run.id);
    discarded.state = GraduationRunState::Discarded;
    crate::graduation::save_run(&fx.app, &mut discarded).unwrap();
    let fresh = restart(&fx, &run.id).expect("a restart");
    assert_eq!(fresh.input.prompt, run.input.prompt);
    assert_eq!(fresh.stream_id, stream.id);
    assert_eq!(fresh.standing_work, StandingWork::Keep);
    assert_eq!(fresh.sent_back_from_run_id.as_deref(), Some(done.id.as_str()));
    assert_eq!(fresh.restarted_from_run_id.as_deref(), Some(run.id.as_str()));
}

// GRD-FR-JYQT, GRD-FR-VKEN: the pull request end archived the change, so the
// correction of an apply run is no apply run. It names the change in words.
#[test]
fn a_correction_of_an_apply_run_carries_no_openspec_data() {
    let fx = Fixture::new();
    fx.allow_execution();
    let stream = fx.stream("editor");
    let mut done = ended(&fx, &stream, "", GraduationRunState::Completed);
    done.openspec = Some(RunOpenSpec::of_phase(PHASE_APPLY, CHANGE));
    crate::graduation::save_run(&fx.app, &mut done).unwrap();
    fx.hold_stream(&stream.id);

    let run = start_send_back_run(&fx.app, &done.id, "Wrong label").expect("a run");
    assert!(run.openspec.is_none());
    assert_eq!(run.input.draft_id, "");
    assert_eq!(run.listing_name(), format!("Apply {CHANGE}"));
    assert!(run.input.prompt.starts_with(&format!(
        "The OpenSpec change \"{CHANGE}\" is implemented on this branch.\n\n# Sent back"
    )));
}

// GRD-FR-BWZO: each refusal names its code and makes no run.
#[test]
fn a_refused_send_back_makes_no_run() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let done = ended(&fx, &stream, "", GraduationRunState::Completed);
    let failed = ended(&fx, &stream, "", GraduationRunState::Failed);
    let mut rework = ended(&fx, &stream, "", GraduationRunState::Completed);
    rework.openspec = Some(RunOpenSpec::of_phase(PHASE_REWORK, CHANGE));
    crate::graduation::save_run(&fx.app, &mut rework).unwrap();
    let mut gone = ended(&fx, &stream, "", GraduationRunState::Completed);
    gone.stream_id = "no-such-stream".into();
    crate::graduation::save_run(&fx.app, &mut gone).unwrap();
    let count = || crate::graduation::project_queue(&fx.app).unwrap().runs.len();
    let before = count();

    let image = crate::graduation::image_preflight(&fx.app).expect_err("no image is configured");
    for (run_id, text, code) in [
        (&done.id, " \n", "blank_instruction"),
        (&failed.id, "Wrong", "run_state_not_permitted: failed"),
        (&rework.id, "Wrong", "run_state_not_permitted: completed"),
        (&gone.id, "Wrong", "unknown_stream"),
        (&done.id, "Wrong", image.as_str()),
    ] {
        assert_eq!(start_send_back_run(&fx.app, run_id, text).unwrap_err(), code);
    }
    assert_eq!(count(), before);
}
