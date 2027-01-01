//! An accept at another place than the active worktree (`EDN-edit-destination.md`),
//! on a real repository with a stream and a second worktree.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tauri::Manager as _;

use super::*;
use crate::edit_destination::ERR_DESTINATION_MISSING;
use crate::edit_redirect::tests::Fixture as Repository;
use crate::streams::WorkStream;

pub(super) const FILE: &str = "specs/a.md";
pub(super) const CHANGED: &str = "# A\n\nA new line.\n";

pub(super) struct Site {
    pub(super) repo: Repository,
    pub(super) root: fs::RootFs,
    pub(super) store: fs::RootFs,
    pub(super) thread_id: String,
}

impl Site {
    /// The repository on `main`, with one open edit of `specs/a.md`.
    pub(super) fn new() -> (Site, PromptChangeProposal) {
        Site::with("# A\n", CHANGED)
    }

    /// The same, where the file holds `before` and the edit proposes `after`.
    pub(super) fn with(before: &str, after: &str) -> (Site, PromptChangeProposal) {
        let repo = Repository::new();
        let project = repo.handle();
        let root = project.state::<ProjectState>().require_root().unwrap();
        let store = project.state::<ProjectState>().require_store().unwrap();
        assert_ne!(root.path(), store.path());
        assign(&root, &[(FILE, ArtifactType::Doc)]);
        std::fs::write(root.path().join(FILE), before).unwrap();
        let thread = comments::open_discussion_in(
            &store,
            &root,
            &DiscussionTarget::Artifact { artifact_id: FILE.into() },
            None,
            "@arch change it".into(),
            Vec::new(),
            comments::Stamp { by: &human(), at: "2026-01-01T00:00:00Z" },
        )
        .expect("discussion");
        let site = Site { repo, root, store, thread_id: thread.id };
        let recorded = record_prompt_proposal(
            &site.app(),
            &site.root,
            &site.store,
            NewPromptProposal {
                artifact_id: FILE,
                change: ProposedChange::Content(after),
                rationale: "It misses a line.",
                agent: &agent(),
                thread_id: &site.thread_id,
            },
        )
        .expect("recorded");
        (site, recorded)
    }

    pub(super) fn app(&self) -> tauri::AppHandle<tauri::test::MockRuntime> {
        self.repo.handle()
    }

    pub(super) fn target(&self, destination: &EditDestination) -> Target {
        edit_destination::target_of(&self.app(), &self.root, destination).expect("a place")
    }

    pub(super) fn accept(
        &self,
        proposal: &PromptChangeProposal,
        target: &Target,
    ) -> Result<PromptDecisionOutcome, String> {
        let hunk_ids: Vec<String> = proposal.ledger.iter().map(|row| row.id.clone()).collect();
        self.accept_some(proposal, &hunk_ids, target)
    }

    pub(super) fn accept_some(
        &self,
        proposal: &PromptChangeProposal,
        hunk_ids: &[String],
        target: &Target,
    ) -> Result<PromptDecisionOutcome, String> {
        let (by, app) = (human(), self.app());
        let request = BatchRequest {
            proposal_id: &proposal.id,
            hunk_ids,
            feedback: None,
            by: &by,
            tells: true,
            target,
        };
        let tracker = app.state::<ContentTracker>();
        accept_batch(&app, &self.root, &self.store, request, &tracker)
    }

    pub(super) fn undo(&self, id: &str) -> Result<PromptDecisionOutcome, String> {
        let app = self.app();
        let tracker = app.state::<ContentTracker>();
        undo_acceptance(&app, &self.root, &self.store, id, &human(), &tracker, true)
    }

    /// The causes of the changes that the windows hear of, from now on.
    pub(super) fn causes(&self) -> Arc<Mutex<Vec<String>>> {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let sink = heard.clone();
        self.app().listen(PROMPT_PROPOSALS_CHANGED, move |event| {
            let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
            sink.lock().unwrap().push(payload["cause"].as_str().unwrap_or("").to_string());
        });
        heard
    }

    pub(super) fn read(&self, id: &str) -> PromptChangeProposal {
        read_proposal(&self.store, id).unwrap()
    }

    fn last_comment(&self) -> String {
        let thread = comments::fold_artifact_discussion(&self.store, FILE).pop().unwrap();
        thread.comments.last().unwrap().body.clone()
    }

    fn active_text(&self) -> String {
        std::fs::read_to_string(self.root.path().join(FILE)).unwrap()
    }
}

pub(super) fn text_in(stream: &WorkStream) -> String {
    std::fs::read_to_string(stream.worktree().join(FILE)).unwrap()
}

pub(super) fn on_stream(stream: &WorkStream) -> EditDestination {
    EditDestination::Stream { stream_id: stream.id.clone() }
}

// EDN-FR-TMEN, EDN-FR-ZWZC, EDN-FR-HICV, EDN-FR-KLLN, PCP-FR-NTEQ, PCP-FR-IYQE: an
// accept on a stream writes and commits there alone, says where it is, and is taken
// back there. The branch and the file of the author do not change.
#[test]
fn an_accept_on_a_stream_leaves_the_active_worktree_alone() {
    let (site, proposal) = Site::new();
    let stream = site.repo.stream("task one");
    let before = (site.repo.branch(), site.active_text());
    let done = site.accept(&proposal, &site.target(&on_stream(&stream))).expect("accepted");
    assert!(done.resolved);
    assert_eq!(text_in(&stream), CHANGED);
    assert_eq!(site.repo.commits_ahead(&stream), 1);
    assert_eq!((site.repo.branch(), site.active_text()), before);
    let landed = done.proposal.ledger[0].landed_at.clone().expect("a place");
    assert_eq!(landed.branch.as_deref(), Some(stream.branch.as_str()));
    assert!(done.proposal.undoable.is_some());
    assert_eq!(done.proposal.elsewhere.as_ref(), Some(&landed));
    assert!(site.last_comment().contains(&format!("on the branch `{}`", stream.branch)));

    let undone = site.undo(&proposal.id).expect("undone");
    assert_eq!(text_in(&stream), "# A\n");
    assert_eq!(site.repo.commits_ahead(&stream), 2);
    assert_eq!(undone.proposal.ledger[0].landed_at, None);
    assert_eq!(site.active_text(), before.1);
}

// EDN-FR-ZWZC, EDN-FR-TSRK, PCP-FR-GKKM: an accept in another worktree makes no
// commit. A folder that Git does not list is no place, and an undo needs its place.
#[test]
fn an_accept_in_another_worktree_makes_no_commit() {
    let (site, proposal) = Site::new();
    let folder = tempfile::TempDir::new().unwrap();
    let path = std::fs::canonicalize(folder.path()).unwrap().join("hld-update");
    let repo = site.repo.repo();
    let made = repo.worktree("hld-update", &path, None).expect("a worktree");
    let place = EditDestination::Worktree { path: path.display().to_string() };
    site.accept(&proposal, &site.target(&place)).expect("accepted");
    assert_eq!(std::fs::read_to_string(path.join(FILE)).unwrap(), CHANGED);
    assert_eq!(site.active_text(), "# A\n");
    let other = git2::Repository::open(&path).unwrap();
    let tip = other.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(tip.message().ok(), Some("seed"), "the author commits there");

    let elsewhere = EditDestination::Worktree { path: folder.path().display().to_string() };
    let refused = edit_destination::target_of(&site.app(), &site.root, &elsewhere).unwrap_err();
    assert_eq!(refused, ERR_DESTINATION_MISSING);

    std::fs::remove_dir_all(&path).unwrap();
    made.prune(None).unwrap();
    assert_eq!(site.undo(&proposal.id).unwrap_err(), ERR_FILE_CHANGED);
}

/// The journal of an acceptance of the one edit of `proposal` that stopped.
fn journal_of(site: &Site, proposal: &PromptChangeProposal, landed: Option<&LandedAt>) -> Journal {
    let mut journal = serde_json::json!({
        "operationId": "o1", "proposalId": proposal.id, "artifactId": FILE, "path": FILE,
        "priorSha256": fs::sha256_bytes(b"# A\n"),
        "candidateSha256": fs::sha256_bytes(CHANGED.as_bytes()),
        "commentId": "c9", "eventId": "e9", "threadId": site.thread_id,
        "commentBody": "Accepted.", "createdAt": now_rfc3339(),
        "hunkId": proposal.ledger[0].id, "resolves": true, "commentBy": human(),
    });
    if let Some(landed) = landed {
        journal["landedAt"] = serde_json::to_value(landed).unwrap();
    }
    serde_json::from_value(journal).unwrap()
}

// PCP-FR-14, EDN-FR-TMEN: a crash after the write at a stream is settled from the file
// of the stream. The file of the active worktree matches neither checksum.
#[test]
fn a_crash_is_settled_from_the_file_of_the_destination() {
    let (site, proposal) = Site::new();
    let stream = site.repo.stream("task one");
    let landed = site.target(&on_stream(&stream)).landed;
    let dir = proposals_dir(&site.store).unwrap();
    let journal = journal_of(&site, &proposal, Some(&landed));
    std::fs::write(dir.join(format!("{}.prior", proposal.id)), "# A\n").unwrap();
    site.store.write_toml_atomic(dir.join(format!("{}.journal", proposal.id)), &journal).unwrap();
    std::fs::write(stream.worktree().join(FILE), CHANGED).unwrap();

    reconcile(&site.app(), &site.root, &site.store, &proposal.id).expect("settled");
    let settled = site.read(&proposal.id);
    assert_eq!(settled.state, PromptProposalState::Accepted);
    assert_eq!(settled.ledger[0].landed_at.as_ref(), Some(&landed));
    assert_eq!(site.repo.commits_ahead(&stream), 1);
}

// EDN-FR-BUCE, EDN-FR-VERN, EDN-FR-XHOI, EDN-FR-VITX, EDN-FR-KZAK: an accept for the start of a task
// writes no file and can be taken back. The start writes it to the branch. A text that
// the branch does not take is open again.
#[test]
fn an_accept_for_a_start_is_written_when_the_task_starts() {
    let (site, proposal) = Site::new();
    let waits = Target::at_start("t1", "Onboard");
    let done = site.accept(&proposal, &waits).expect("accepted");
    assert!(done.resolved && done.proposal.undoable.is_some());
    assert_eq!(site.active_text(), "# A\n");
    assert!(site.last_comment().contains("start of the task \"Onboard\""));
    site.undo(&proposal.id).expect("undone");
    assert_eq!(site.read(&proposal.id).state, PromptProposalState::Pending);

    site.accept(&proposal, &waits).expect("accepted again");
    let stream = site.repo.stream("t1");
    write_waiting_edits(&site.app(), "t2", &stream.id);
    assert_eq!(site.repo.commits_ahead(&stream), 0, "another item starts");
    write_waiting_edits(&site.app(), "t1", &stream.id);
    assert_eq!(text_in(&stream), CHANGED);
    assert_eq!(site.repo.commits_ahead(&stream), 1);
    let landed = site.read(&proposal.id).ledger[0].landed_at.clone().unwrap();
    assert_eq!(landed.destination, on_stream(&stream));
}

// EDN-FR-XHOI, EDN-FR-VITX, EDN-FR-KZAK, PCP-FR-NTEQ: the edits that the branch takes
// are written, and each other one is open again, also where the branch has no folder.
// An edit that is open again has no undo.
#[test]
fn an_edit_that_the_branch_does_not_take_is_open_again() {
    let text =
        |a: &str, b: &str, c: &str| format!("# A\n\n{a}\n\nkept 1\n\n{b}\n\nkept 2\n\n{c}\n");
    let states = |record: &PromptChangeProposal| {
        record.ledger.iter().map(|row| (row.state, row.landed_at.is_some())).collect::<Vec<_>>()
    };
    let (open, landed) = ((HunkState::Pending, false), (HunkState::Accepted, true));
    let waits = Target::at_start("t1", "Onboard");
    for is_gone in [false, true] {
        let (site, proposal) = Site::with(&text("one", "two", "three"), &text("1", "2", "3"));
        assert_eq!(proposal.ledger.len(), 3);
        site.accept(&proposal, &waits).expect("accepted");
        let stream = site.repo.stream("t1");
        std::fs::write(stream.worktree().join(FILE), text("one", "mine", "three")).unwrap();
        if is_gone {
            std::fs::remove_dir_all(stream.worktree()).unwrap();
        }
        let causes = site.causes();
        write_waiting_edits(&site.app(), "t1", &stream.id);
        assert_eq!(causes.lock().unwrap().last().map(String::as_str), Some("reconciled"));
        let now = site.read(&proposal.id);
        assert_eq!(now.state, PromptProposalState::Pending);
        if is_gone {
            assert_eq!(states(&now), [open, open, open]);
            assert_eq!(served(&site.app(), &site.store, &now).undoable, None);
        } else {
            assert_eq!(states(&now), [landed, open, landed]);
            assert_eq!(text_in(&stream), text("1", "mine", "3"));
        }
    }
}

// EDN-FR-KLLN: two accepts of one proposal can have two places. The comment that ends
// it names the one that the agent does not read, also where a rejection ends it.
#[test]
fn the_decision_comment_names_each_other_place() {
    let text =
        |a: &str, b: &str, c: &str| format!("# A\n\n{a}\n\nkept 1\n\n{b}\n\nkept 2\n\n{c}\n");
    for ends_with_reject in [false, true] {
        let (site, proposal) = Site::with(&text("one", "two", "three"), &text("1", "2", "3"));
        let stream = site.repo.stream("t1");
        std::fs::write(stream.worktree().join(FILE), text("one", "two", "three")).unwrap();
        let ids: Vec<String> = proposal.ledger.iter().map(|row| row.id.clone()).collect();
        site.accept_some(&proposal, &ids[..1], &site.target(&on_stream(&stream))).unwrap();
        let here = Target::active(&site.root);
        if ends_with_reject {
            site.accept_some(&proposal, &ids[1..2], &here).unwrap();
            let by = human();
            let request = DecisionRequest {
                proposal_id: &proposal.id,
                decision: Decision::Decline,
                hunk: None,
                feedback: None,
                by: &by,
                target: None,
            };
            let tracker = ContentTracker::default();
            decide(&site.app(), &site.root, &site.store, request, &tracker).unwrap();
        } else {
            site.accept_some(&proposal, &ids[1..], &here).unwrap();
        }
        let expected = format!("1 accepted edit is on the branch `{}`.", stream.branch);
        assert!(site.last_comment().contains(&expected), "{}", site.last_comment());
    }
}

// PCP-FR-LGXQ, PCR-FR-XKKQ: the whole text of a legacy proposal would remove what only
// the other branch has, so it goes only where the file is the same.
#[test]
fn a_legacy_proposal_replaces_no_other_text_of_a_branch() {
    let (site, proposal) = Site::new();
    let dir = proposals_dir(&site.store).unwrap();
    std::fs::remove_file(dir.join(format!("{}.hunks", proposal.id))).unwrap();
    std::fs::write(dir.join(format!("{}.content", proposal.id)), CHANGED).unwrap();
    let legacy = site.read(&proposal.id);
    let stream = site.repo.stream("t1");
    let place = site.target(&on_stream(&stream));
    std::fs::write(stream.worktree().join(FILE), "# A\n\nOnly here.\n").unwrap();
    assert_eq!(site.accept(&legacy, &place).unwrap_err(), ERR_ANCHOR_LOST);
    assert_eq!(text_in(&stream), "# A\n\nOnly here.\n");
    std::fs::write(stream.worktree().join(FILE), "# A\n").unwrap();
    site.accept(&legacy, &place).expect("the file is the same");
    assert_eq!(text_in(&stream), CHANGED);
}

/// Put the files of `proposal` where an older build kept them in `worktree`. An older
/// build wrote no place.
fn as_an_older_build(site: &Site, proposal: &PromptChangeProposal, worktree: &Path) -> PathBuf {
    let old = worktree.join(".synthesis/proposals");
    std::fs::create_dir_all(&old).unwrap();
    let dir = proposals_dir(&site.store).unwrap();
    for ext in ["toml", "hunks", "undo", "journal", "prior"] {
        let name = format!("{}.{ext}", proposal.id);
        let Ok(text) = std::fs::read_to_string(dir.join(&name)) else { continue };
        let text = match (ext, text.find("[landedAt")) {
            ("undo" | "journal", Some(at)) => text[..at].to_string(),
            _ => text,
        };
        std::fs::write(old.join(&name), text).unwrap();
        std::fs::remove_file(dir.join(&name)).unwrap();
    }
    old
}

// PCP-FR-VVZO, PCP-FR-01: the proposals of each worktree move into the store, one time.
// A kept acceptance then names the worktree that held it. A file that is no proposal
// stays, and so does each source while a copy fails.
#[test]
fn the_proposals_of_an_older_build_move_into_the_store() {
    let (site, proposal) = Site::new();
    site.accept(&proposal, &Target::active(&site.root)).expect("accepted");
    let old = as_an_older_build(&site, &proposal, site.root.path());
    std::fs::write(old.join("notes.txt"), "mine").unwrap();
    let left = || {
        let entries = std::fs::read_dir(&old).unwrap();
        entries.map(|e| e.unwrap().file_name().into_string().unwrap()).collect::<BTreeSet<_>>()
    };
    let before = left();
    // A folder at the name of a copy makes that copy fail.
    let blocked = proposals_dir(&site.store).unwrap().join(format!("{}.undo", proposal.id));
    std::fs::create_dir_all(blocked.join("x")).unwrap();
    moving::move_in(&site.app(), &site.root, &site.store);
    assert_eq!(left(), before);

    std::fs::remove_dir_all(&blocked).unwrap();
    moving::move_in(&site.app(), &site.root, &site.store);
    assert_eq!(site.read(&proposal.id).state, PromptProposalState::Accepted);
    assert_eq!(left(), BTreeSet::from(["notes.txt".to_string()]));
    let kept: toml::Table = site.store.read_toml(blocked).unwrap();
    assert_eq!(kept["landedAt"]["destination"]["kind"].as_str(), Some("worktree"));
}

// PCP-FR-VVZO, PCP-FR-14, EDN-FR-TMEN: an operation of an older build that stopped in
// another worktree is settled from the file of that worktree.
#[test]
fn an_older_operation_is_settled_in_the_worktree_that_held_it() {
    let (site, proposal) = Site::new();
    let folder = tempfile::TempDir::new().unwrap();
    let path = std::fs::canonicalize(folder.path()).unwrap().join("other");
    site.repo.repo().worktree("other", &path, None).expect("a worktree");
    std::fs::write(path.join(FILE), CHANGED).unwrap();
    let dir = proposals_dir(&site.store).unwrap();
    std::fs::write(dir.join(format!("{}.prior", proposal.id)), "# A\n").unwrap();
    let journal = journal_of(&site, &proposal, None);
    site.store.write_toml_atomic(dir.join(format!("{}.journal", proposal.id)), &journal).unwrap();
    as_an_older_build(&site, &proposal, &path);

    reconcile::on_content_root_mounted(&site.app(), &site.root, &site.store);
    let settled = site.read(&proposal.id);
    assert_eq!(settled.state, PromptProposalState::Accepted);
    assert_eq!(settled.ledger[0].landed_at.as_ref().map(|l| l.name.as_str()), Some("other"));
    assert_eq!(site.active_text(), "# A\n");
}

// EDN-FR-VAFA, EDN-FR-BKER, EDN-FR-DLXK: the choices name the open tasks of
// the plan, and the ones that cite the changed feature stand first. A hunk that waits for
// an item of the plan stays, and one whose item is gone is open again.
#[test]
fn the_open_tasks_of_the_plan_are_the_choices() {
    use crate::factory::orchestrator::tests_fake::flow_harness;
    let h = flow_harness();
    let id = crate::factory::inbox::tests_accept::propose_hld_change(&h);
    let (app, root, store) = (h.handle(), h.root(), h.machine_store());
    let record = read_proposal(&store, &id).unwrap();
    let found = edit_destination::destinations_of(&app, &root, &store, Some(&record));
    let tasks: Vec<_> =
        found.options.iter().filter(|o| o.is_task).map(|o| (o.name.as_str(), o.fits)).collect();
    assert_eq!(tasks, [("T1", true), ("T2", true), ("D1", false)]);
    let last = found.options.last().unwrap();
    assert_eq!(last.destination, EditDestination::Active);
    assert_eq!(found.selected.as_ref(), Some(last), "no repository, so no main branch");

    // HLI-FR-RIGY, HLI-FR-EKPW: a task that the HLD alone links fits too.
    h.write("docs/HLD.md", "# HLD\n\n- **A-1 Login.** The user signs in with a token.\n  `d1`\n");
    let found = edit_destination::destinations_of(&app, &root, &store, Some(&record));
    assert!(found.options.iter().any(|o| o.name == "D1" && o.fits));

    let tracker = ContentTracker::default();
    for (item, state) in [("t1", HunkState::Accepted), ("zz", HunkState::Pending)] {
        let record = read_proposal(&store, &id).unwrap();
        let ids: Vec<String> = record.ledger.iter().map(|row| row.id.clone()).collect();
        let target = Target::at_start(item, "A task");
        let by = human();
        let request = BatchRequest {
            proposal_id: &id,
            hunk_ids: &ids,
            feedback: None,
            by: &by,
            tells: false,
            target: &target,
        };
        accept_batch(&app, &root, &store, request, &tracker).unwrap();
        waiting::reopen_orphans(&app, &store, &read_proposal(&store, &id).unwrap());
        assert_eq!(read_proposal(&store, &id).unwrap().ledger[0].state, state, "{item}");
        if state == HunkState::Accepted {
            undo_acceptance(&app, &root, &store, &id, &by, &tracker, false).unwrap();
        }
    }
}
