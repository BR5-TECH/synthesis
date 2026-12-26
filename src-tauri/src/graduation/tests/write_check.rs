//! The main branch write check of a graduation start (`GRD-graduation.md`
//! GRD-FR-WJLO, GRD-FR-MOWZ).
//!
//! The fixture repository has no remote, so its local `main` or `master` is
//! the default branch and no GitHub read is made.

use super::*;
use crate::git::write_guard::commands::WriteGuardState;

impl Fixture {
    /// Ask for the main branch write check on this application.
    fn arm_write_guard(&self) {
        self.app.manage(WriteGuardState::offline());
    }

    /// The author confirms writes to the project's own branch.
    fn confirm_main_write(&self) {
        let session = self.app.state::<WriteGuardState>().session();
        crate::git::write_guard::confirm_for_test(&session, &self.root(), &self.branch());
    }

    fn queued_runs(&self) -> usize {
        crate::graduation::list_graduation_queue(self.app.clone(), Default::default())
            .expect("the queue")
            .runs
            .len()
    }
}

// GRD-FR-WJLO: a stream start and a stream restart check the branch of the
// stream they name. An unconfirmed main branch in the active worktree refuses
// neither, because the draft is stored on the `synthesis` branch. A stream that
// holds an unconfirmed main branch refuses both before anything is enqueued.
#[test]
fn a_stream_start_and_restart_check_the_named_stream_and_not_the_active_branch() {
    let fx = Fixture::new();
    fx.allow_execution();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let own = fx.stream("editor");
    let on_main = fx.stream("landing");
    change_runs::on_the_main_branch(&fx, &on_main);
    let draft = fx.draft("guarded");
    let start = |stream_id: &str| {
        crate::graduation::start_graduation(
            fx.app.clone(),
            draft.clone(),
            stream_id.to_string(),
            StandingWork::Keep,
            None,
            None,
            Default::default(),
        )
        .map_err(|refused| refused.to_string())
    };
    let is_unconfirmed = |outcome: Result<GraduationRun, String>| {
        let refused = outcome.unwrap_err();
        assert!(refused.starts_with(crate::git::ERR_MAIN_BRANCH_WRITE_UNCONFIRMED), "{refused}");
    };

    is_unconfirmed(start(&on_main.id));
    assert_eq!(fx.queued_runs(), 0, "a refused start made no run");
    let run = start(&own.id).expect("the active branch takes no check");

    crate::graduation::discard_graduation_run(
        fx.app.clone(),
        run.id.clone(),
        None,
        Default::default(),
    )
    .unwrap();
    let restart = |stream_id: &str| {
        crate::graduation::restart_graduation_run(
            fx.app.clone(),
            run.id.clone(),
            stream_id.to_string(),
            StandingWork::Keep,
            None,
            Default::default(),
        )
    };
    let before = fx.queued_runs();
    is_unconfirmed(restart(&on_main.id));
    assert_eq!(fx.queued_runs(), before, "a refused restart made no run");
    restart(&own.id).expect("the active branch takes no check");
}

// GRD-FR-WJLO: a direct start checks the pinned branch, and refuses before it
// creates anything.
#[test]
fn a_direct_start_on_an_unconfirmed_main_branch_is_refused() {
    let fx = Fixture::new();
    fx.allow_execution();
    fx.arm_write_guard();
    let draft = fx.committed_draft("direct");
    let start = || {
        crate::graduation::start_direct_graduation(
            fx.app.clone(),
            draft.clone(),
            fx.root().to_string_lossy().into_owned(),
            fx.branch(),
            Default::default(),
        )
    };
    let refused = start().unwrap_err();
    assert!(
        refused.to_string().starts_with(crate::git::ERR_MAIN_BRANCH_WRITE_UNCONFIRMED),
        "{refused}"
    );
    assert_eq!(fx.queued_runs(), 0);

    fx.confirm_main_write();
    assert!(start().is_ok());
}

// GRD-FR-MOWZ: a run that is already enqueued commits with no further check,
// also when the session holds no confirmation, as after a relaunch.
#[test]
fn an_enqueued_run_commits_with_no_further_check() {
    let fx = Fixture::new();
    let exclude = fx.repo().path().join("info/exclude");
    std::fs::create_dir_all(exclude.parent().expect("a folder")).expect("the folder");
    std::fs::write(&exclude, "statistics/\n").expect("the exclude file");
    fx.arm_write_guard();
    let draft = fx.committed_draft("direct");
    let run = fx.direct("Add the empty state.", &draft);

    let run = fx.drive(
        &run,
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]),
    );
    assert_eq!(run.state, GraduationRunState::Completed);
    assert_eq!(run.commits.len(), 1, "the run committed on the unconfirmed main branch");
}

// GRD-FR-WJLO: a restart of a discarded direct run checks the branch the run
// pinned. A pin to an unconfirmed main branch is refused before a run is made,
// also when the active worktree holds another branch.
#[test]
fn a_restart_of_a_direct_run_pinned_to_an_unconfirmed_main_branch_is_refused() {
    let fx = Fixture::new();
    fx.allow_execution();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let pinned = fx.branch();
    let draft = fx.committed_draft("direct");
    fx.other_branch("elsewhere");
    let original = fx.direct("Add the empty state.", &draft);
    crate::graduation::discard_graduation_run(
        fx.app.clone(),
        original.id.clone(),
        None,
        Default::default(),
    )
    .unwrap();
    fx.check_out("elsewhere");
    fx.arm_write_guard();
    let before = fx.queued_runs();
    let restart = || {
        crate::graduation::restart_graduation_run(
            fx.app.clone(),
            original.id.clone(),
            String::new(),
            StandingWork::Keep,
            None,
            Default::default(),
        )
    };

    let refused = restart().unwrap_err();
    assert!(
        refused.to_string().starts_with(crate::git::ERR_MAIN_BRANCH_WRITE_UNCONFIRMED),
        "{refused}"
    );
    assert!(refused.contains(&format!("\"branch\":\"{pinned}\"")), "{refused}");
    assert_eq!(fx.queued_runs(), before, "a refused restart made no run");

    let session = fx.app.state::<WriteGuardState>().session();
    crate::git::write_guard::confirm_for_test(&session, &fx.root(), &pinned);
    let restarted = restart().expect("the confirmed pin takes the restart");
    assert_eq!(restarted.direct_target.as_ref().unwrap().branch, pinned);
}

// GRD-FR-MOWZ, GRD-FR-BLCR: the revert of a run that started past the check
// runs no check, also after a relaunch. The revert commit lands on the
// unconfirmed main branch.
#[test]
fn a_revert_after_a_relaunch_runs_no_check() {
    let fx = Fixture::new();
    let draft = fx.committed_draft("direct");
    let run = fx.direct("Add the empty state.", &draft);
    let done = fx.drive(
        &run,
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]),
    );
    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    let main = fx.branch();
    // The session after a relaunch holds no confirmation.
    fx.arm_write_guard();
    let guard = crate::git::write_guard::commands::require_branch_write(
        &fx.app,
        &fx.root(),
        Some(&main),
        "commit_paths",
    );
    assert!(guard.is_err(), "the branch is an unconfirmed main branch");

    let reverted = crate::graduation::revert_graduation_run(
        fx.app.clone(),
        done.id.clone(),
        Default::default(),
    )
    .expect("the revert runs no check");

    assert_eq!(reverted.reverts.len(), 1);
    assert_eq!(reverted.reverts[0].branch, main);
    let tip = super::git_support::tip(&fx.repo(), &main).to_string();
    assert_eq!(reverted.reverts[0].commit, tip, "the revert commit is on {main}");
}
