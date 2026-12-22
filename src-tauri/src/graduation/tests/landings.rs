//! Landings, and the completed runs of a branch (`GRD-graduation.md`
//! GRD-FR-PXQN, GRD-FR-BHFP, GRD-FR-RVXK, GRD-FR-MACY, GRD-FR-MOWZ;
//! `WKS-work-streams.md`).

use super::git_support::tip;
use super::pr_summary_turn::commit_on_branch;
use super::run_summary::ready_with;
use super::*;

/// A completed stream run that committed `path`, with a run summary titled
/// `title` where one is given.
fn completed_stream_run(
    fx: &Fixture,
    stream: &crate::streams::WorkStream,
    path: &str,
    title: Option<&str>,
) -> GraduationRun {
    let run = fx.enqueue(stream, &format!("Write {path}."));
    let review = match title {
        Some(title) => ready_with(serde_json::json!({ "title": title, "description": "d" })),
        None => Turn::ready(),
    };
    let done =
        fx.drive(&run, ScriptedDispatch::new(vec![Turn::work().writing(path, "1\n"), review]));
    assert_eq!(done.state, GraduationRunState::Completed, "{done:?}");
    done
}

/// Land a stream on its base branch, as a pull request that merged would: the
/// base branch moves to the stream tip, and each completed run of the stream
/// that made a commit records a landing there.
fn land_on_base(fx: &Fixture, stream: &crate::streams::WorkStream) {
    let repo = fx.repo();
    let stream_tip = tip(&repo, &stream.branch);
    repo.reference(
        &format!("refs/heads/{}", stream.base_branch),
        stream_tip,
        true,
        "land the stream",
    )
    .expect("the base branch moves");
    let queue = project_queue(&fx.app).expect("a queue");
    for summary in queue.runs.iter().filter(|run| run.stream_id == stream.id) {
        let mut run = fx.reload(&summary.id);
        if run.state != GraduationRunState::Completed || run.commits.is_empty() {
            continue;
        }
        run.landings.push(Landing {
            branch: stream.base_branch.clone(),
            commit: stream_tip.to_string(),
            at: crate::notes::now_rfc3339(),
        });
        save_run(&fx.app, &mut run).expect("saved");
    }
}

/// Every file the run store holds, with its bytes.
fn store_files(fx: &Fixture) -> BTreeMap<String, String> {
    tree_under(fx.store.path())
}

/// A completed run record with one landing, for the pure listing.
fn landed(id: &str, branch: &str, commit: git2::Oid, at: &str) -> GraduationRun {
    let mut run = GraduationRun::new_for_test(id, &format!("draft-{id}"), at);
    run.state = GraduationRunState::Completed;
    run.commits = vec![commit.to_string()];
    run.landings = vec![Landing {
        branch: branch.to_string(),
        commit: commit.to_string(),
        at: at.to_string(),
    }];
    run
}

// GRD-FR-PXQN: a direct run records one landing when it completes: its pinned
// branch, its last commit, and the time. The wire shape is camelCase.
#[test]
fn a_completed_direct_run_records_a_landing_on_its_pinned_branch() {
    let fx = Fixture::new();
    let draft = fx.committed_draft("direct");
    let run = fx.direct("Add the empty state.", &draft);
    let done = fx.drive(
        &run,
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]),
    );

    assert_eq!(done.state, GraduationRunState::Completed);
    let branch = fx.branch();
    assert_eq!(done.landings.len(), 1, "{:?}", done.landings);
    let landing = &done.landings[0];
    assert_eq!(landing.branch, branch);
    assert_eq!(Some(&landing.commit), done.commits.last());
    assert_eq!(landing.commit, tip(&fx.repo(), &branch).to_string());
    assert!(!landing.at.is_empty());
    let wire = serde_json::to_value(&done).unwrap();
    assert_eq!(wire["landings"][0]["branch"], branch);
    assert_eq!(wire["landings"][0]["commit"], landing.commit);
}

// GRD-FR-PXQN: a direct run that made no commit records no landing, and a stream
// run records none when it completes.
#[test]
fn a_run_with_no_commit_and_a_stream_run_record_no_landing_at_completion() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let draft = fx.committed_draft("direct");
    // On the stream's working copy, where the draft's own statistics are not
    // written, a turn that writes nothing makes no commit.
    let run =
        fx.direct_in(&stream.worktree(), &stream.branch, Some(&stream), "Change nothing.", &draft);
    let done = fx.drive(&run, ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]));
    assert_eq!(done.state, GraduationRunState::Completed);
    assert!(done.commits.is_empty(), "{:?}", done.checkpoint.changed_paths);
    assert!(done.landings.is_empty());

    let done = completed_stream_run(&fx, &stream, "src/a.ts", None);
    assert_eq!(done.commits.len(), 1);
    assert!(done.landings.is_empty());
}

// GRD-FR-BHFP: the completed runs of a branch are the runs with a landing on it
// whose commit the tip reaches, oldest landing first, with their kind, their
// draft and their run summary. A landing on another branch, a landing the tip
// does not reach, and a run that is not completed are not listed.
#[test]
fn the_listing_keeps_reached_landings_in_landing_order() {
    let fx = Fixture::new();
    let repo = fx.repo();
    let first = commit_on_branch(&repo, "feature/x", "a.txt", "a\n");
    let second = commit_on_branch(&repo, "feature/x", "b.txt", "b\n");
    let unreached = commit_on_branch(&repo, "feature/y", "c.txt", "c\n");
    let tip = tip(&repo, "feature/x");

    let mut direct = landed("g-direct", "feature/x", second, "2026-11-06T10:00:02Z");
    direct.direct_target = Some(DirectTarget {
        worktree_path: "/w".to_string(),
        worktree_name: "w".to_string(),
        branch: "feature/x".to_string(),
    });
    let mut summarized = landed("g-early", "feature/x", first, "2026-11-06T10:00:01Z");
    summarized.run_summary =
        Some(RunSummary { title: "Early".to_string(), description: "d".to_string() });
    let tie = landed("g-tie", "feature/x", first, "2026-11-06T10:00:02Z");
    let elsewhere = landed("g-other-branch", "feature/y", unreached, "2026-11-06T10:00:00Z");
    let not_reached = landed("g-unreached", "feature/x", unreached, "2026-11-06T10:00:00Z");
    let mut discarded = landed("g-discarded", "feature/x", first, "2026-11-06T10:00:00Z");
    discarded.state = GraduationRunState::Discarded;
    // A run that is not a draft run is never listed, whatever it carries.
    let mut summary_run = landed("g-pr", "feature/x", first, "2026-11-06T10:00:00Z");
    summary_run.pr_summary = Some(PrSummaryData {
        name: "Summarize feature/x".to_string(),
        head: "feature/x".to_string(),
        base: "main".to_string(),
        mode: PrSummaryMode::Diff,
        head_tip: None,
        merge_base: None,
        inputs: Vec::new(),
        result: None,
    });
    // A landing commit that is no object id, or no object, is not reached.
    let mut garbled = landed("g-garbled", "feature/x", first, "2026-11-06T10:00:00Z");
    garbled.landings[0].commit = "not an object id".to_string();
    let mut missing = landed("g-missing", "feature/x", first, "2026-11-06T10:00:00Z");
    missing.landings[0].commit = "1".repeat(40);

    let listed = crate::graduation::landings::completed_runs_on(
        &repo,
        tip,
        "feature/x",
        vec![
            direct,
            summarized,
            tie,
            elsewhere,
            not_reached,
            discarded,
            summary_run,
            garbled,
            missing,
        ],
    );

    let ids: Vec<&str> = listed.iter().map(|run| run.run_id.as_str()).collect();
    assert_eq!(ids, vec!["g-early", "g-direct", "g-tie"], "oldest first, ties in run order");
    assert_eq!(listed[0].kind, CompletedRunKind::Draft);
    assert_eq!(listed[0].title, "draft-g-early");
    assert_eq!(listed[0].draft_id, "draft-g-early");
    assert_eq!(listed[0].run_summary.as_ref().unwrap().title, "Early");
    assert_eq!(listed[1].kind, CompletedRunKind::Direct);
    assert!(listed[1].run_summary.is_none());
    let wire = serde_json::to_value(&listed[0]).unwrap();
    assert_eq!(wire["runId"], "g-early");
    assert_eq!(wire["draftName"], "draft-g-early");
    assert_eq!(wire["kind"], "draft");
    assert_eq!(wire["landing"]["branch"], "feature/x");
    assert_eq!(wire["runSummary"]["title"], "Early");
}

// GRD-FR-BHFP: the command lists a direct run's landing while the branch tip
// reaches it, and drops it once the branch is moved back past it. It writes
// nothing to the run store. A branch that does not exist returns
// `unknown branch`.
#[test]
fn the_command_follows_the_branch_tip_writes_nothing_and_refuses_an_unknown_branch() {
    let fx = Fixture::new();
    let draft = fx.committed_draft("direct");
    let run = fx.direct("Add the empty state.", &draft);
    let before_run = tip(&fx.repo(), &fx.branch());
    let done = fx.drive(
        &run,
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]),
    );
    let branch = fx.branch();

    let store_before = store_files(&fx);
    let listed = branch_completed_runs_blocking(&fx.app, &branch).expect("listed");
    assert_eq!(store_files(&fx), store_before, "the read writes nothing");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].run_id, done.id);
    assert_eq!(listed[0].kind, CompletedRunKind::Direct);
    assert_eq!(listed[0].title, "editor draft");

    // The branch is reset to before the run's commit: the tip reaches it no more.
    let repo = fx.repo();
    let commit = repo.find_commit(before_run).unwrap();
    repo.reset(commit.as_object(), git2::ResetType::Hard, None).unwrap();
    assert!(branch_completed_runs_blocking(&fx.app, &branch).expect("listed").is_empty());

    assert_eq!(
        branch_completed_runs_blocking(&fx.app, "feature/none").unwrap_err(),
        crate::changes::ERR_UNKNOWN_BRANCH,
    );
}

// GRD-FR-BHFP, GRD-FR-RVXK: a run with a revert commit that the tip reaches is
// not listed. A revert commit that the tip does not reach leaves the run listed.
#[test]
fn a_reached_revert_takes_a_run_off_the_listing() {
    let fx = Fixture::new();
    let repo = fx.repo();
    let work = commit_on_branch(&repo, "feature/x", "a.txt", "a\n");
    let other_revert = commit_on_branch(&repo, "feature/y", "b.txt", "b\n");
    let revert = commit_on_branch(&repo, "feature/x", "a.txt", "undone\n");
    let tip = tip(&repo, "feature/x");

    let mut reverted = landed("g-reverted", "feature/x", work, "2026-11-06T10:00:00Z");
    reverted.reverts = vec![Landing {
        branch: "feature/x".to_string(),
        commit: revert.to_string(),
        at: "2026-11-06T10:00:05Z".to_string(),
    }];
    let mut reverted_elsewhere = landed("g-kept", "feature/x", work, "2026-11-06T10:00:01Z");
    reverted_elsewhere.reverts = vec![Landing {
        branch: "feature/y".to_string(),
        commit: other_revert.to_string(),
        at: "2026-11-06T10:00:05Z".to_string(),
    }];

    let listed = crate::graduation::landings::completed_runs_on(
        &repo,
        tip,
        "feature/x",
        vec![reverted, reverted_elsewhere],
    );

    let ids: Vec<&str> = listed.iter().map(|run| run.run_id.as_str()).collect();
    assert_eq!(ids, vec!["g-kept"]);
}

// GRD-FR-RVXK, GRD-FR-BHFP: the revert of a completed direct run records the
// branch and the last revert commit on the run, and the run leaves the listing
// of that branch. The run stays `completed`.
#[test]
fn a_reverted_direct_run_records_its_revert_and_leaves_the_listing() {
    let fx = Fixture::new();
    let draft = fx.committed_draft("direct");
    let run = fx.direct("Add the empty state.", &draft);
    let done = fx.drive(
        &run,
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]),
    );
    let branch = fx.branch();
    assert_eq!(branch_completed_runs_blocking(&fx.app, &branch).expect("listed").len(), 1);

    let reverted = crate::graduation::revert_graduation_run(
        fx.app.clone(),
        done.id.clone(),
        Default::default(),
    )
    .expect("reverted");

    assert_eq!(reverted.state, GraduationRunState::Completed);
    assert_eq!(reverted.reverts.len(), 1);
    assert_eq!(reverted.reverts[0].branch, branch);
    assert_eq!(reverted.reverts[0].commit, tip(&fx.repo(), &branch).to_string());
    let stored = runs::load_run(&fx.app, &done.id).expect("stored");
    assert_eq!(stored.reverts, reverted.reverts, "the revert is durable");
    assert!(branch_completed_runs_blocking(&fx.app, &branch).expect("listed").is_empty());
}

// GRD-FR-MACY: a `combine` run captures the run summaries of the runs whose work
// is on the head branch, in landing order, and skips each run with no summary.
#[test]
fn a_combine_run_captures_the_summaries_of_the_runs_landed_on_its_head() {
    let fx = Fixture::new();
    fx.app.manage(crate::graduation::driver::drive::SpawnTripwire::default());
    let stream = fx.stream("editor");
    let first = completed_stream_run(&fx, &stream, "src/a.ts", Some("First change"));
    completed_stream_run(&fx, &stream, "src/b.ts", None);
    let third = completed_stream_run(&fx, &stream, "src/c.ts", Some("Third change"));
    land_on_base(&fx, &stream);
    fx.other_branch("release");

    let summaries = completed_run_summaries(&fx.app, &stream.base_branch);
    let ids: Vec<&str> = summaries.iter().map(|input| input.run_id.as_str()).collect();
    assert_eq!(ids, vec![first.id.as_str(), third.id.as_str()]);
    assert_eq!(summaries[0].title, "First change");
    assert_eq!(summaries[0].description, "d");

    let run = crate::graduation::start_pull_request_summary(
        fx.app.clone(),
        stream.base_branch.clone(),
        "release".to_string(),
        PrSummaryMode::Combine,
        Default::default(),
    )
    .expect("started");
    assert_eq!(run.pr_summary.as_ref().unwrap().inputs, summaries);
}

// GRD-FR-MACY: a head whose landed runs carry no summary is refused with
// `no_run_summaries`, and nothing is enqueued.
#[test]
fn a_combine_run_over_landed_runs_with_no_summary_is_refused() {
    let fx = Fixture::new();
    fx.app.manage(crate::graduation::driver::drive::SpawnTripwire::default());
    let stream = fx.stream("editor");
    completed_stream_run(&fx, &stream, "src/a.ts", None);
    land_on_base(&fx, &stream);
    fx.other_branch("release");
    // The run landed on the head, and carries no summary.
    let landed = branch_completed_runs_blocking(&fx.app, &stream.base_branch).unwrap();
    assert_eq!(landed.len(), 1);
    assert!(landed[0].run_summary.is_none());
    let runs_before = project_queue(&fx.app).map(|queue| queue.runs.len()).unwrap_or(0);

    let refused = crate::graduation::start_pull_request_summary(
        fx.app.clone(),
        stream.base_branch.clone(),
        "release".to_string(),
        PrSummaryMode::Combine,
        Default::default(),
    )
    .unwrap_err();

    assert_eq!(refused, ERR_NO_RUN_SUMMARIES);
    assert_eq!(project_queue(&fx.app).map(|queue| queue.runs.len()).unwrap_or(0), runs_before);
}

// GRD-FR-RVXK, GRD-FR-BHFP, GRD-FR-MACY: a stream run that the author reverted
// in the stream lands with the merge, and its revert keeps it off the listing
// of the base branch and out of the inputs of a `combine` run.
#[test]
fn a_run_reverted_in_its_stream_stays_off_the_base_branch_listing_and_the_combine() {
    let fx = Fixture::new();
    fx.app.manage(crate::graduation::driver::drive::SpawnTripwire::default());
    let stream = fx.stream("editor");
    let kept = completed_stream_run(&fx, &stream, "src/a.ts", Some("Kept change"));
    let undone = completed_stream_run(&fx, &stream, "src/b.ts", Some("Undone change"));

    let reverted = crate::graduation::revert_graduation_run(
        fx.app.clone(),
        undone.id.clone(),
        Default::default(),
    )
    .expect("reverted in the stream");
    assert_eq!(reverted.reverts[0].branch, stream.branch);
    land_on_base(&fx, &stream);
    fx.other_branch("release");

    let listed = branch_completed_runs_blocking(&fx.app, &stream.base_branch).unwrap();
    let ids: Vec<&str> = listed.iter().map(|run| run.run_id.as_str()).collect();
    assert_eq!(ids, vec![kept.id.as_str()], "the reverted run is not listed");
    let run = crate::graduation::start_pull_request_summary(
        fx.app.clone(),
        stream.base_branch.clone(),
        "release".to_string(),
        PrSummaryMode::Combine,
        Default::default(),
    )
    .expect("started");
    let inputs = &run.pr_summary.as_ref().unwrap().inputs;
    let ids: Vec<&str> = inputs.iter().map(|input| input.run_id.as_str()).collect();
    assert_eq!(ids, vec![kept.id.as_str()]);
    assert_eq!(inputs[0].title, "Kept change");
}
