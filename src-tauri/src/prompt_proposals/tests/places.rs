//! The places that an accepted edit can go to (`EDN-edit-destination.md`), on a real
//! repository with streams, a second worktree, and a plan.

use tauri::Manager as _;

use super::destinations::{on_stream, text_in, Site, CHANGED};
use super::*;
use crate::edit_destination::{
    choose, destinations_of, DestinationReason, EditDestinationChoice, ERR_DESTINATION_MISSING,
    ERR_DESTINATION_REQUIRED, ERR_UNKNOWN_DESTINATION,
};
use crate::edit_redirect::{set_in, EditRedirectChoice};
use crate::factory::orchestrator::store::{home, update};
use crate::factory::orchestrator::tests_fake::{plan_body, FLOW};

impl Site {
    fn places(&self, proposal: &PromptChangeProposal) -> crate::edit_destination::EditDestinations {
        let record = self.read(&proposal.id);
        destinations_of(&self.app(), &self.root, &self.store, Some(&record))
    }

    fn place_for(
        &self,
        proposal: &PromptChangeProposal,
        named: Option<EditDestination>,
    ) -> Result<Target, String> {
        target_for(&self.app(), &self.root, &self.store, &proposal.id, named, "accept_hunk")
    }

    /// A worktree of the author on a branch of its own.
    fn worktree(&self, name: &str) -> (tempfile::TempDir, String) {
        let folder = tempfile::TempDir::new().unwrap();
        let path = std::fs::canonicalize(folder.path()).unwrap().join(name);
        self.repo.repo().worktree(name, &path, None).expect("a worktree");
        (folder, path.display().to_string())
    }

    /// The plan of the Factory tests, where the task `t1` has the branch of `stream`.
    fn plan_with(&self, stream: &str) {
        use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
        std::fs::create_dir_all(self.root.path().join(".synthesis")).unwrap();
        std::fs::write(self.root.path().join(FLOW), plan_body().to_string()).unwrap();
        let settings = DeliverySettings {
            source: DeliverySourceChoice::plan(),
            ..DeliverySettings::default()
        };
        crate::project_settings::save_delivery_settings_to(&self.root, &settings).unwrap();
        update(&home(&self.app()).unwrap(), |state| {
            state.task_mut("t1").stream_id = Some(stream.to_string());
            Ok(())
        })
        .unwrap();
    }
}

// EDN-FR-VAFA, EDN-FR-PHMD, EDN-FR-NTFF, EDN-FR-XJSX: each place that stands, one time.
// The working copy of a stream is no worktree of the author, and a place whose folder is
// gone is none. A stream that the session chose is the default, and a direct choice of
// the session is not.
#[test]
fn each_place_that_stands_is_a_choice_one_time() {
    let (site, proposal) = Site::new();
    let (free, busy, gone) =
        (site.repo.stream("free"), site.repo.stream("busy"), site.repo.stream("gone"));
    crate::streams::claim_stream(&site.app(), &busy.id, "r1").unwrap();
    std::fs::remove_dir_all(gone.worktree()).unwrap();
    let (_other, _) = site.worktree("hld-update");
    let (_lost, lost) = site.worktree("lost");
    std::fs::remove_dir_all(lost).unwrap();

    let found = site.places(&proposal);
    let mut seen: Vec<_> = found
        .options
        .iter()
        .map(|o| (o.destination.kind(), o.name.as_str(), o.is_main, o.busy))
        .collect();
    let active = seen.pop().unwrap();
    assert_eq!((active.0, active.2), ("active", true));
    seen.sort_unstable();
    assert_eq!(
        seen,
        [
            ("stream", "busy", false, true),
            ("stream", "free", false, false),
            ("worktree", "hld-update", false, false),
        ]
    );
    assert_eq!((found.selected, found.reason), (None, None), "main is no default");

    set_in(&site.app(), EditRedirectChoice::Stream { stream_id: free.id.clone() }).unwrap();
    let found = site.places(&proposal);
    assert_eq!(found.reason, Some(DestinationReason::Session));
    assert_eq!(found.selected.map(|o| o.destination), Some(on_stream(&free)));
    set_in(&site.app(), EditRedirectChoice::Direct).unwrap();
    assert_eq!(site.places(&proposal).selected, None);
}

// EDN-FR-QSCR, EDN-FR-TSRK, EDN-FR-GTGG, EDN-FR-FWKY, EDN-FR-KZAK: a choice stands for
// the proposal while its place stands. A choice of no place records nothing. A new
// stream leaves the redirect of the typed edits alone.
#[test]
fn a_choice_stands_while_its_place_stands() {
    let (site, proposal) = Site::new();
    let choose = |choice| {
        choose(&site.app(), &site.root, &site.store, &proposal.id, choice)
            .map(|_| site.places(&proposal))
    };
    let causes = site.causes();
    let (_folder, path) = site.worktree("lost");
    std::fs::remove_dir_all(&path).unwrap();
    for (choice, code) in [
        (EditDestinationChoice::Stream { stream_id: "nope".into() }, ERR_UNKNOWN_DESTINATION),
        (EditDestinationChoice::TaskStart { item_id: "nope".into() }, ERR_UNKNOWN_DESTINATION),
        (EditDestinationChoice::Worktree { path }, ERR_DESTINATION_MISSING),
        (EditDestinationChoice::Worktree { path: "/".into() }, ERR_DESTINATION_MISSING),
    ] {
        assert_eq!(choose(choice).unwrap_err(), code);
    }
    assert_eq!(site.read(&proposal.id).destination, None);
    assert!(causes.lock().unwrap().is_empty());
    assert_eq!(site.place_for(&proposal, None).unwrap_err(), ERR_DESTINATION_REQUIRED);

    let found = choose(EditDestinationChoice::NewStream { name: "hld notes".into() }).unwrap();
    assert_eq!(*causes.lock().unwrap(), ["held"]);
    assert_eq!(found.reason, Some(DestinationReason::Chosen));
    let EditDestination::Stream { stream_id } = found.selected.unwrap().destination else {
        panic!("a stream")
    };
    assert_eq!(crate::edit_redirect::get_in(&site.app()), None);
    let target = site.place_for(&proposal, None).unwrap();
    assert_eq!(target.stream_id(), Some(stream_id.as_str()));

    let stream = crate::streams::stream_by_id(&site.app(), &stream_id).unwrap();
    std::fs::remove_dir_all(stream.worktree()).unwrap();
    assert_eq!(site.place_for(&proposal, None).unwrap_err(), ERR_DESTINATION_REQUIRED);
}

// EDN-FR-QCMQ, PCP-FR-RDSM: the check of a main branch runs on the branch of the place,
// and not on the active one.
#[test]
fn only_a_place_on_a_main_branch_asks_for_the_confirmation() {
    let (site, proposal) = Site::new();
    let stream = site.repo.stream("docs");
    let (_folder, other) = site.worktree("hld-update");
    let main = site.repo.branch();
    let asks = |place: EditDestination| match site.place_for(&proposal, Some(place)) {
        Ok(_) => false,
        Err(code) => {
            assert!(crate::git::write_guard::is_write_guard_refusal(&code), "{code}");
            true
        }
    };
    assert!(asks(EditDestination::Active));
    assert!(!asks(on_stream(&stream)));
    assert!(!asks(EditDestination::Worktree { path: other.clone() }));

    // The author works on another branch, and the second worktree holds the main one.
    let repo = site.repo.repo();
    let tip = repo.head().unwrap().peel_to_commit().unwrap();
    repo.branch("work", &tip, false).unwrap();
    repo.set_head("refs/heads/work").unwrap();
    let second = git2::Repository::open(&other).unwrap();
    second.set_head(&format!("refs/heads/{main}")).unwrap();
    assert!(!asks(EditDestination::Active));
    assert!(asks(EditDestination::Worktree { path: other }));
}

// EDN-FR-TSRK, EDN-FR-XHOI, EDN-FR-VAFA: a task that started since the author read the
// line has a branch, so an accept for its start goes there. The list gives that branch
// the name of the task.
#[test]
fn an_accept_for_a_start_that_is_over_goes_to_the_branch() {
    for is_late in [false, true] {
        let (site, proposal) = Site::new();
        let stream = site.repo.stream("factory-t1");
        let at_start = || Some(EditDestination::TaskStart { item_id: "t1".into() });
        // The task starts between the check of the place and the accept.
        let late = is_late.then(|| Target::at_start("t1", "T1"));
        site.plan_with(&stream.id);
        let target = late.unwrap_or_else(|| site.place_for(&proposal, at_start()).unwrap());
        let done = site.accept(&proposal, &target).expect("accepted");
        assert_eq!(text_in(&stream), CHANGED, "is_late {is_late}");
        assert_eq!(site.repo.commits_ahead(&stream), 1);
        let landed = done.proposal.ledger[0].landed_at.clone().unwrap();
        assert_eq!((landed.name.as_str(), landed.destination), ("T1", on_stream(&stream)));
        let tasks: Vec<_> = site.places(&proposal).options;
        let named =
            tasks.iter().filter(|o| o.is_task).map(|o| (o.destination.kind(), o.name.as_str()));
        assert_eq!(
            named.collect::<Vec<_>>(),
            [("stream", "T1"), ("task_start", "T2"), ("task_start", "D1")]
        );
    }
}

/// A task of the project that is no item of the plan.
fn standalone(site: &Site, name: &str) -> String {
    crate::tasks::create_task_at_root(&site.root, Some(name)).unwrap().task.id
}

/// A run of the task on the stream.
fn run_on(
    site: &Site,
    id: &str,
    task: &str,
    stream: &str,
    state: crate::graduation::GraduationRunState,
) {
    let mut run = crate::graduation::GraduationRun::new_for_test(id, task, "2026-01-01T00:00:00Z");
    run.project_key = site.app().state::<ProjectState>().slot_key();
    run.stream_id = stream.to_string();
    run.state = state;
    crate::graduation::save_run(&site.app(), &mut run).unwrap();
}

// EDN-FR-BKER, EDN-FR-FGPQ, EDN-FR-VAFA: a task with no item of the plan is a choice too:
// at its start, and then at the stream that its run works on. A stream with the runs of
// two tasks keeps its own name. A discarded run gives its task no stream.
#[test]
fn a_task_with_no_plan_item_is_a_choice_before_and_after_its_start() {
    use crate::graduation::GraduationRunState as State;
    let (site, proposal) = Site::new();
    let (task, stream) = (standalone(&site, "Refund receipt"), site.repo.stream("work"));
    let seen = || {
        let options = site.places(&proposal).options;
        let named = options.into_iter().map(|o| (o.destination, o.name, o.is_task));
        named.filter(|(d, ..)| d.kind() != "active").collect::<Vec<_>>()
    };
    let at_start = EditDestination::TaskStart { item_id: format!("task:{task}") };
    let stream_alone = (on_stream(&stream), "work".to_string(), false);
    let waits = (at_start.clone(), "Refund receipt".to_string(), true);
    assert_eq!(seen(), [waits.clone(), stream_alone.clone()]);

    run_on(&site, "r0", &task, &stream.id, State::Discarded);
    assert_eq!(seen(), [waits, stream_alone.clone()]);
    run_on(&site, "r1", &task, &stream.id, State::Working);
    assert_eq!(seen(), [(on_stream(&stream), "Refund receipt".to_string(), true)]);
    let target = site.place_for(&proposal, Some(at_start)).unwrap();
    assert_eq!(target.stream_id(), Some(stream.id.as_str()));

    run_on(&site, "r2", "another", &stream.id, State::Completed);
    assert_eq!(seen(), [stream_alone]);

    // The work of a merged pull request is over, so nothing more goes to its branch.
    let merged = crate::graduation::RunPullRequest {
        number: 1,
        url: "https://github.com/acme/shop/pull/1".into(),
        state: crate::graduation::PullRequestState::Merged,
        head: stream.branch.clone(),
        base: stream.base_branch.clone(),
        created_at: String::new(),
        state_checked_at: String::new(),
    };
    crate::streams::record_stream_pull_request(&site.app(), &stream.id, Some(merged)).unwrap();
    assert!(seen().iter().all(|(place, ..)| *place != on_stream(&stream)));
    let refused = site.place_for(&proposal, Some(on_stream(&stream))).unwrap_err();
    assert_eq!(refused, ERR_DESTINATION_MISSING);
}

// EDN-FR-XHOI: each start of the task writes the edit that waits for it: a run on a
// stream, and a run in the active worktree, where the text gets a commit of its own.
#[test]
fn each_start_of_a_task_writes_the_edit_that_waits() {
    for is_direct in [false, true] {
        let (site, proposal) = Site::new();
        let (task, stream) = (standalone(&site, "Refund receipt"), site.repo.stream("work"));
        let at_start = EditDestination::TaskStart { item_id: format!("task:{task}") };
        site.accept(&proposal, &site.target(&at_start)).expect("accepted");
        let place = if is_direct { EditDestination::Active } else { on_stream(&stream) };
        write_edits_of_task(&site.app(), "another", &place);
        assert_eq!(text_in(&stream), "# A\n");
        write_edits_of_task(&site.app(), &task, &place);
        let file = site.root.path().join(super::destinations::FILE);
        let here = std::fs::read_to_string(file).unwrap();
        if is_direct {
            assert_eq!(here, CHANGED);
            let repo = site.repo.repo();
            let head = repo.head().unwrap().peel_to_commit().unwrap();
            assert_eq!(head.summary().ok().flatten(), Some("Edit specs/a.md"));
        } else {
            assert_eq!((text_in(&stream).as_str(), here.as_str()), (CHANGED, "# A\n"));
            assert_eq!(site.repo.commits_ahead(&stream), 1);
        }
    }
}

// EDN-FR-TSRK: a start that read what waits just before the accept was written did not
// see it, so the accept follows it to the branch.
#[test]
fn an_accept_that_the_start_did_not_see_follows_it() {
    let (site, proposal) = Site::new();
    let stream = site.repo.stream("factory-t1");
    let done = site.accept(&proposal, &Target::at_start("t1", "T1")).expect("accepted");
    site.plan_with(&stream.id);
    let waits = EditDestination::TaskStart { item_id: "t1".into() };
    let tracker = ContentTracker::default();
    let (app, root, store) = (site.app(), &site.root, &site.store);
    let done = waiting::follow_start(&app, root, store, done, &waits, &tracker).unwrap();
    assert_eq!(text_in(&stream), CHANGED);
    assert_eq!(done.proposal.elsewhere.map(|l| l.destination), Some(on_stream(&stream)));
}

// EDN-FR-DLXK: the edit of a task that is deleted waits for the author again, with no
// read of the proposals of its file.
#[test]
fn an_edit_that_waits_for_a_deleted_task_is_open_again() {
    let (site, proposal) = Site::new();
    let task = standalone(&site, "Refund receipt");
    let at_start = EditDestination::TaskStart { item_id: format!("task:{task}") };
    site.accept(&proposal, &site.target(&at_start)).expect("accepted");
    reopen_all_orphans(&site.app());
    assert_eq!(site.read(&proposal.id).state, PromptProposalState::Accepted);
    std::fs::remove_dir_all(site.root.path().join(".synthesis/drafts")).unwrap();
    reopen_all_orphans(&site.app());
    assert_eq!(site.read(&proposal.id).state, PromptProposalState::Pending);
}
