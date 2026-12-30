//! An accept at another place than the active worktree (`EDN-edit-destination.md`),
//! on a real repository with a stream and a second worktree.

use std::sync::{Arc, Mutex};

use tauri::Manager as _;

use super::*;
use crate::edit_destination::{ERR_DESTINATION_MISSING, ERR_DESTINATION_REQUIRED};
use crate::edit_redirect::tests::Fixture as Repository;
use crate::streams::WorkStream;

const FILE: &str = "specs/a.md";
const CHANGED: &str = "# A\n\nA new line.\n";

struct Site {
    repo: Repository,
    root: fs::RootFs,
    thread_id: String,
}

impl Site {
    /// The repository on `main`, with one open edit of `specs/a.md`.
    fn new() -> (Site, PromptChangeProposal) {
        let repo = Repository::new();
        let project = repo.handle();
        let root = project.state::<ProjectState>().require_root().unwrap();
        assign(&root, &[(FILE, ArtifactType::Doc)]);
        let thread = comments::open_discussion_in(
            &root,
            &root,
            &DiscussionTarget::Artifact { artifact_id: FILE.into() },
            None,
            "@arch change it".into(),
            Vec::new(),
            comments::Stamp { by: &human(), at: "2026-01-01T00:00:00Z" },
        )
        .expect("discussion");
        let site = Site { repo, root, thread_id: thread.id };
        let recorded = record_prompt_proposal(
            &site.app(),
            &site.root,
            &site.root,
            NewPromptProposal {
                artifact_id: FILE,
                change: ProposedChange::Content(CHANGED),
                rationale: "It misses a line.",
                agent: &agent(),
                thread_id: &site.thread_id,
            },
        )
        .expect("recorded");
        (site, recorded)
    }

    fn app(&self) -> tauri::AppHandle<tauri::test::MockRuntime> {
        self.repo.handle()
    }

    fn target(&self, destination: &EditDestination) -> Target {
        edit_destination::target_of(&self.app(), &self.root, destination).expect("a place")
    }

    fn accept(
        &self,
        proposal: &PromptChangeProposal,
        target: &Target,
    ) -> Result<PromptDecisionOutcome, String> {
        let hunk_ids: Vec<String> = proposal.ledger.iter().map(|row| row.id.clone()).collect();
        let (by, app) = (human(), self.app());
        let request = BatchRequest {
            proposal_id: &proposal.id,
            hunk_ids: &hunk_ids,
            feedback: None,
            by: &by,
            tells: true,
            target,
        };
        let tracker = app.state::<ContentTracker>();
        accept_batch(&app, &self.root, &self.root, request, &tracker)
    }

    fn undo(&self, id: &str) -> Result<PromptDecisionOutcome, String> {
        let app = self.app();
        let tracker = app.state::<ContentTracker>();
        undo_acceptance(&app, &self.root, &self.root, id, &human(), &tracker, true)
    }

    /// The causes of the changes that the windows hear of, from now on.
    fn causes(&self) -> Arc<Mutex<Vec<String>>> {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let sink = heard.clone();
        self.app().listen(PROMPT_PROPOSALS_CHANGED, move |event| {
            let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
            sink.lock().unwrap().push(payload["cause"].as_str().unwrap_or("").to_string());
        });
        heard
    }

    fn read(&self, id: &str) -> PromptChangeProposal {
        read_proposal(&self.root, id).unwrap()
    }

    fn last_comment(&self) -> String {
        let thread = comments::fold_artifact_discussion(&self.root, FILE).pop().unwrap();
        thread.comments.last().unwrap().body.clone()
    }

    fn active_text(&self) -> String {
        std::fs::read_to_string(self.root.path().join(FILE)).unwrap()
    }
}

fn text_in(stream: &WorkStream) -> String {
    std::fs::read_to_string(stream.worktree().join(FILE)).unwrap()
}

fn on_stream(stream: &WorkStream) -> EditDestination {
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

// PCP-FR-14, EDN-FR-TMEN: a crash after the write at a stream is settled from the file
// of the stream. The file of the active worktree matches neither checksum.
#[test]
fn a_crash_is_settled_from_the_file_of_the_destination() {
    let (site, proposal) = Site::new();
    let stream = site.repo.stream("task one");
    let landed = site.target(&on_stream(&stream)).landed;
    let dir = proposals_dir(&site.root).unwrap();
    let hunk = proposal.ledger[0].id.clone();
    let journal = serde_json::json!({
        "operationId": "o1", "proposalId": proposal.id, "artifactId": FILE, "path": FILE,
        "priorSha256": fs::sha256_bytes(b"# A\n"), "candidateSha256": fs::sha256_bytes(CHANGED.as_bytes()),
        "commentId": "c9", "eventId": "e9", "threadId": site.thread_id, "commentBody": "Accepted.",
        "createdAt": now_rfc3339(), "hunkId": hunk, "resolves": true,
        "commentBy": human(), "landedAt": landed,
    });
    let journal: Journal = serde_json::from_value(journal).unwrap();
    std::fs::write(dir.join(format!("{}.prior", proposal.id)), "# A\n").unwrap();
    site.root.write_toml_atomic(dir.join(format!("{}.journal", proposal.id)), &journal).unwrap();
    std::fs::write(stream.worktree().join(FILE), CHANGED).unwrap();

    reconcile(&site.app(), &site.root, &site.root, &proposal.id).expect("settled");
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

    let (site, proposal) = Site::new();
    site.accept(&proposal, &waits).expect("accepted");
    let stream = site.repo.stream("t1");
    std::fs::write(stream.worktree().join(FILE), "Another text.\n").unwrap();
    let causes = site.causes();
    write_waiting_edits(&site.app(), "t1", &stream.id);
    assert_eq!(*causes.lock().unwrap(), ["reconciled"]);
    assert_eq!(text_in(&stream), "Another text.\n");
    let open = site.read(&proposal.id);
    assert_eq!((open.state, &open.ledger[0].landed_at), (PromptProposalState::Pending, &None));
}

// EDN-FR-FWKY, EDN-FR-GTGG, EDN-FR-QCMQ, EDN-FR-KZAK: on the default branch with no choice an accept
// is refused and decides nothing. The choice of the author then stands for the proposal,
// and only a main branch asks for its confirmation.
#[test]
fn an_accept_with_no_destination_is_refused_until_the_author_chooses() {
    let (site, proposal) = Site::new();
    let (app, root) = (site.app(), &site.root);
    let place = |named| target_for(&app, root, root, &proposal.id, named, "accept_hunk");
    assert_eq!(place(None).unwrap_err(), ERR_DESTINATION_REQUIRED);
    let refused = place(Some(EditDestination::Active)).unwrap_err();
    assert!(crate::git::write_guard::is_write_guard_refusal(&refused), "{refused}");
    let stream = site.repo.stream("docs");
    let causes = site.causes();
    set_destination(&app, root, &proposal.id, on_stream(&stream)).unwrap();
    assert_eq!(*causes.lock().unwrap(), ["held"]);
    assert_eq!(place(None).unwrap().stream_id(), Some(stream.id.as_str()));
    assert_eq!(site.read(&proposal.id).state, PromptProposalState::Pending);
}

// PCP-FR-VVZO, PCP-FR-01: the proposals of each worktree move into the store, one time.
// A kept acceptance then names the worktree that held it.
#[test]
fn the_proposals_of_an_older_build_move_into_the_store() {
    let (site, proposal) = Site::new();
    site.accept(&proposal, &Target::active(&site.root)).expect("accepted");
    let store_dir = tempfile::TempDir::new().unwrap();
    let store = fs::RootFs::for_root(store_dir.path());
    let old = site.root.path().join(".synthesis/proposals");
    std::fs::create_dir_all(&old).unwrap();
    let dir = proposals_dir(&site.root).unwrap();
    for ext in ["toml", "hunks", "undo"] {
        let name = format!("{}.{ext}", proposal.id);
        let text = std::fs::read_to_string(dir.join(&name)).unwrap();
        // An older build wrote no place.
        let text = match (ext, text.find("[landedAt")) {
            ("undo", Some(at)) => text[..at].to_string(),
            _ => text,
        };
        std::fs::write(old.join(&name), text).unwrap();
    }
    std::fs::write(old.join("notes.txt"), "mine").unwrap();
    for _ in 0..2 {
        moving::move_in(&site.app(), &site.root, &store);
        assert_eq!(read_proposal(&store, &proposal.id).unwrap().id, proposal.id);
    }
    let left: Vec<_> = std::fs::read_dir(&old).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, ["notes.txt"]);
    let kept: toml::Table = store
        .read_toml(proposals_dir(&store).unwrap().join(format!("{}.undo", proposal.id)))
        .unwrap();
    assert_eq!(kept["landedAt"]["destination"]["kind"].as_str(), Some("worktree"));
}

// EDN-FR-VAFA, EDN-FR-PHMD, EDN-FR-BKER, EDN-FR-DLXK: the choices name the open tasks of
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
