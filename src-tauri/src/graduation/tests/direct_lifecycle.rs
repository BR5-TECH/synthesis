//! Direct graduation: restart, the task lifecycle and the queue events
//! (`GSU-graduation-start.md` GSU-FR-PVFP, `GRD-graduation.md` GRD-FR-BSNI).

use super::*;
use tauri::Listener;

/// GRD-FR-PNMU, GSU-FR-NPFB: a restart of a discarded direct run works on the
/// worktree and branch the discarded run pinned, whatever is active now, and
/// makes no clean check.
#[test]
fn a_restart_uses_the_pinned_worktree_and_branch() {
    let fx = Fixture::new();
    fx.allow_execution();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let pinned = fx.branch();
    let task = fx.committed_task("direct");
    // Made after the commit, so the branch it checks out still holds the
    // project's own settings.
    fx.other_branch("elsewhere");
    let original = fx.start_direct(&task).expect("a direct run");
    crate::graduation::discard_graduation_run(
        fx.app.clone(),
        original.id.clone(),
        None,
        Default::default(),
    )
    .unwrap();
    // CTL-FR-JIAA: the discard of the author is a decision.
    let store = fx.app.state::<crate::project::ProjectState>().require_store().unwrap();
    let entries = crate::conversation::decisions::read(&store);
    let words: Vec<&str> = entries.iter().map(|e| e.words.as_str()).collect();
    assert_eq!(words, [format!("You discarded the run of {}", original.input.task_name)]);
    // The discarded run's work stays in the worktree, and the author moved on.
    std::fs::write(fx.root().join("left-over.md"), "kept\n").unwrap();
    fx.check_out("elsewhere");

    let restarted = crate::graduation::restart_graduation_run(
        fx.app.clone(),
        original.id.clone(),
        "a-stream-the-caller-names".into(),
        StandingWork::CommitAndPush,
        Some("ignored".into()),
        Default::default(),
    )
    .expect("restarted");

    assert_eq!(restarted.direct_target, original.direct_target);
    assert_eq!(restarted.direct_target.as_ref().unwrap().branch, pinned);
    assert_eq!(restarted.standing_work, StandingWork::Keep);
    assert!(restarted.standing_work_message.is_none());
    assert_eq!(restarted.restarted_from_run_id.as_deref(), Some(original.id.as_str()));
    assert_eq!(fx.reload(&original.id).state, GraduationRunState::Discarded);
}

/// GSU-FR-NPFB: a worktree whose directory is gone cannot be restarted onto.
#[test]
fn a_restart_onto_a_missing_worktree_is_refused() {
    let fx = Fixture::new();
    fx.allow_execution();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let run = fx.direct_in(Path::new("/no/such/worktree"), "main", None, "p", "d1");
    crate::graduation::discard_graduation_run(
        fx.app.clone(),
        run.id.clone(),
        None,
        Default::default(),
    )
    .unwrap();

    let refused = crate::graduation::restart_graduation_run(
        fx.app.clone(),
        run.id,
        String::new(),
        StandingWork::Keep,
        None,
        Default::default(),
    )
    .unwrap_err();
    assert_eq!(refused, ERR_DIRECT_WORKTREE_MISSING);
}

/// DRS-FR-NZSQ, DRS-FR-KQTW: a direct run locks its task, graduates it when it
/// commits, and releases it when it is discarded, as a stream run does.
#[test]
fn a_direct_run_applies_the_graduated_task_lifecycle() {
    let fx = Fixture::new();
    let task = fx.committed_task("direct");
    let run = fx.direct("work", &task);
    assert!(crate::graduation::require_unlocked_task(&fx.app, &task).is_err());

    let done = fx.drive(
        &run,
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]),
    );
    assert_eq!(done.state, GraduationRunState::Completed);
    let queue = crate::graduation::project_queue(&fx.app).unwrap();
    assert!(crate::graduation::task_graduation_stands(&queue, &task));

    let access = fx.app.state::<crate::fs::FsAccessState>().get().unwrap();
    let root = crate::fs::RootFs::new(fx.root(), access);
    let mut record = crate::tasks::task_record(&root, &task).unwrap();
    crate::tasks::resolve_graduated_status(&fx.app, &mut record);
    assert_eq!(record.status, crate::tasks::TaskStatus::Graduated);
}

/// DRS-FR-KQTW: a discarded direct run releases the status it held.
#[test]
fn discarding_the_only_committing_direct_run_releases_the_task() {
    let fx = Fixture::new();
    let task = fx.committed_task("direct");
    let run = fx.direct("work", &task);
    let done = fx.drive(
        &run,
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]),
    );
    assert_eq!(done.state, GraduationRunState::Completed);
    let mut stored = fx.reload(&run.id);
    stored.state = GraduationRunState::Discarded;
    crate::graduation::save_run(&fx.app, &mut stored).unwrap();
    let queue = crate::graduation::project_queue(&fx.app).unwrap();
    assert!(!crate::graduation::task_graduation_stands(&queue, &task));
}

/// GRD-FR-EFAU: a queue change names the stream and the worktree it is about.
#[test]
fn a_queue_event_names_the_worktree_of_a_direct_run() {
    let fx = Fixture::new();
    let seen = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
    let sink = seen.clone();
    fx.app.listen(GRADUATION_QUEUE_CHANGED, move |event| {
        sink.lock().unwrap().push(serde_json::from_str(event.payload()).unwrap());
    });
    let stream = fx.stream("editor");
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let direct = fx.direct("work", "d1");
    let mut again = fx.reload(&direct.id);
    again.auto_start = false;
    crate::graduation::set_graduation_auto_start(
        fx.app.clone(),
        direct.id.clone(),
        false,
        Default::default(),
    )
    .unwrap();
    let _ = stream;

    let events = seen.lock().unwrap().clone();
    let payload = events.last().expect("a queue event");
    assert_eq!(payload["streamId"], "");
    assert_eq!(payload["worktreePath"], fx.root().to_string_lossy().as_ref());
}

/// GSU-FR-GTRO: a refused start deletes no stream, whichever start refused.
#[test]
fn a_refused_start_keeps_the_stream_that_stood_before_it() {
    let fx = Fixture::new();
    let stream = fx.stream("created in the dialog");
    // The image preflight refuses on a machine with nothing configured.
    let task = fx.committed_task("direct");
    let refused = crate::graduation::start_graduation(
        fx.app.clone(),
        task.clone(),
        stream.id.clone(),
        StandingWork::Keep,
        None,
        None,
        Default::default(),
    );
    assert!(refused.is_err());
    let refused_direct = fx.start_direct(&task);
    assert!(refused_direct.is_err());
    let listed = crate::streams::list_work_streams(fx.app.clone(), Default::default()).unwrap();
    assert!(listed.iter().any(|summary| summary.stream.id == stream.id));
}

// SBY-FR-XOMT, GSU-FR-RNOM: a direct start and a restart share the task. A
// refused start shares nothing.
#[test]
fn a_start_and_a_restart_share_the_task() {
    let fx = Fixture::new();
    fx.allow_execution();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let shares = crate::synthesis_store::tests::ShareLog::install(&fx.app);
    let task = fx.committed_task("direct");
    assert!(fx.start_direct("no-such-task").is_err());
    assert!(shares.take().is_empty());

    let run = fx.start_direct(&task).expect("a direct run");
    assert_eq!(shares.take(), [task.as_str()]);

    crate::graduation::discard_graduation_run(
        fx.app.clone(),
        run.id.clone(),
        None,
        Default::default(),
    )
    .unwrap();
    crate::graduation::restart_graduation_run(
        fx.app.clone(),
        run.id,
        String::new(),
        StandingWork::Keep,
        None,
        Default::default(),
    )
    .expect("restarted");
    assert_eq!(shares.take(), [task.as_str()]);
}

// SBY-FR-XOMT, SBY-FR-VNAE: a change of the status shares the task. A plain
// save, a creation, and a rename share nothing.
#[test]
fn a_status_change_shares_the_task_and_a_save_does_not() {
    use crate::tasks;
    let fx = Fixture::new();
    let shares = crate::synthesis_store::tests::ShareLog::install(&fx.app);
    let task = fx.task("plain");
    let root = crate::fs::RootFs::for_root(fx.root());
    let prompt = tasks::read_task_prompt(&root, &task).unwrap().prompt_path;
    let file = prompt.rsplit('/').next().unwrap().to_string();
    let (app, id) = (fx.app.clone(), task.clone());
    tauri::async_runtime::block_on(async move {
        let text = "typed\n".to_string();
        tasks::save_task_file_contents(
            id.clone(),
            file,
            text,
            None,
            app.clone(),
            Default::default(),
        )
        .await
        .expect("saved");
        tasks::rename_task(id, "renamed".into(), app.clone(), Default::default())
            .await
            .expect("renamed");
        tasks::create_task(Some("new".into()), None, None, app, Default::default())
            .await
            .expect("created");
    });
    assert!(shares.take().is_empty());

    let (app, id) = (fx.app.clone(), task.clone());
    tauri::async_runtime::block_on(async move {
        tasks::set_task_status(id, tasks::TaskStatus::Archived, app, Default::default())
            .await
            .expect("archived");
    });
    assert_eq!(shares.take(), [task.as_str()]);
}
