//! The places that an accepted edit can go to (`EDN-edit-destination.md`), on a real
//! repository with streams, a second worktree, and a plan.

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
