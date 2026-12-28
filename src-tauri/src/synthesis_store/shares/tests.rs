//! Which paths a commit takes from the hidden worktree.

use super::*;
use crate::synthesis_store::repo::{fetch_branch, open_store};
use crate::synthesis_store::sync::tests::{
    book_of, colleague_does, colleague_pushes, with_store, write_in,
};
use crate::synthesis_store::sync::{commit_all, join_remote, push_step, JoinOutcome, PushEnd};
use crate::synthesis_store::tests::{add_bare_remote, World};
use std::path::PathBuf;

const ID: &str = "1a0773af064-0000-5406e765";
const OTHER: &str = "1a202e764bb-0000-f7386e1a";

struct Store {
    world: World,
    dir: PathBuf,
}

impl Store {
    fn new() -> Store {
        let (world, dir) = with_store();
        Store { world, dir }
    }

    /// A store whose tip holds the draft `ID` in the folder `Core`.
    fn with_draft() -> Store {
        let store = Store::new();
        store.write(&format!("Core/{ID}"), "base\n");
        store.pass(&all());
        store
    }

    fn write(&self, folder: &str, text: &str) {
        let base = format!(".synthesis/drafts/{folder}");
        write_in(&self.dir, &format!("{base}/draft.toml"), &format!("updated = '{text}'\n"));
        write_in(&self.dir, &format!("{base}/files/Prompt.md"), text);
    }

    fn file(&self, rel: &str, text: &str) {
        write_in(&self.dir, rel, text);
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(".synthesis/drafts").join(rel)
    }

    fn repo(&self) -> Repository {
        open_store(&self.dir).unwrap()
    }

    fn pass(&self, shares: &Shares) -> Pass {
        commit_shared(&self.repo(), shares).unwrap()
    }

    /// The paths under the drafts root that the tip tracks, with their text.
    fn tip(&self) -> BTreeMap<String, String> {
        let repo = self.repo();
        let mut index = git2::Index::new().unwrap();
        index.read_tree(&repo.head().unwrap().peel_to_tree().unwrap()).unwrap();
        index
            .iter()
            .map(|entry| {
                let text = repo.find_blob(entry.id).unwrap().content().to_vec();
                let path = String::from_utf8(entry.path).unwrap();
                let path = path.strip_prefix(".synthesis/drafts/").unwrap_or(&path).to_string();
                (path, String::from_utf8(text).unwrap())
            })
            .collect()
    }

    fn text(&self, rel: &str) -> Option<String> {
        self.tip().remove(rel)
    }
}

fn all() -> Shares {
    let mut shares = Shares::default();
    shares.add_all();
    shares
}

fn only(id: &str) -> Shares {
    let mut shares = Shares::default();
    shares.add(id.to_string());
    shares
}

fn ids(pass: &Pass) -> Vec<&str> {
    pass.held.iter().map(String::as_str).collect()
}

// SBY-FR-ZNHC, SBY-FR-KDUW: a note and a setting are committed. A new draft and
// an edit of a shared draft are held.
#[test]
fn notes_and_settings_are_committed_and_drafts_are_held() {
    let store = Store::with_draft();
    store.write(&format!("Core/{ID}"), "unfinished\n");
    store.write(OTHER, "new\n");
    store.file(".synthesis/notes/n.toml", "note\n");
    store.file(".synthesis/project.toml", "x = 1\n");

    let pass = store.pass(&Shares::default());

    assert_eq!(pass.outcome, CommitOutcome::Committed);
    assert_eq!(ids(&pass), [ID, OTHER]);
    assert_eq!(store.text(&format!("Core/{ID}/files/Prompt.md")).as_deref(), Some("base\n"));
    assert_eq!(store.text(&format!("{OTHER}/draft.toml")), None);
    assert_eq!(store.text(".synthesis/notes/n.toml").as_deref(), Some("note\n"));
    assert_eq!(store.text(".synthesis/project.toml").as_deref(), Some("x = 1\n"));
    assert_eq!(store.pass(&Shares::default()).outcome, CommitOutcome::Nothing);
}

// SBY-FR-XOMT, SBY-FR-VNAE, DRS-FR-VECL: a share takes the named draft alone.
#[test]
fn a_share_commits_the_named_draft_and_no_other() {
    let store = Store::with_draft();
    store.write(&format!("Core/{ID}"), "finished\n");
    store.write(OTHER, "unfinished\n");

    let pass = store.pass(&only(ID));

    assert_eq!(ids(&pass), [OTHER]);
    assert_eq!(store.text(&format!("Core/{ID}/files/Prompt.md")).as_deref(), Some("finished\n"));
    assert_eq!(store.text(&format!("{OTHER}/files/Prompt.md")), None);
    assert!(store.pass(&all()).held.is_empty());
    assert!(store.text(&format!("{OTHER}/files/Prompt.md")).is_some());
}

// SBY-FR-PJNA: the deletion of a shared draft needs no share. A draft that was
// never shared leaves no trace.
#[test]
fn a_deleted_draft_leaves_the_branch_at_once() {
    let store = Store::with_draft();
    store.write(OTHER, "never shared\n");
    std::fs::remove_dir_all(store.path(&format!("Core/{ID}"))).unwrap();
    std::fs::remove_dir_all(store.path(OTHER)).unwrap();

    let pass = store.pass(&Shares::default());

    assert_eq!(pass.outcome, CommitOutcome::Committed);
    assert!(pass.held.is_empty());
    assert!(store.tip().keys().all(|path| !path.contains(ID) && !path.contains(OTHER)));
}

// SBY-FR-PJNA: a move is shared with the content of the tip, and the unfinished
// text stays on the machine.
#[test]
fn a_moved_draft_with_an_edit_moves_with_its_old_text() {
    let store = Store::with_draft();
    std::fs::create_dir_all(store.path("Server")).unwrap();
    std::fs::rename(store.path(&format!("Core/{ID}")), store.path(&format!("Server/{ID}")))
        .unwrap();
    store.write(&format!("Server/{ID}"), "unfinished\n");

    let pass = store.pass(&Shares::default());

    assert_eq!(ids(&pass), [ID]);
    assert_eq!(store.text(&format!("Server/{ID}/files/Prompt.md")).as_deref(), Some("base\n"));
    assert_eq!(store.text(&format!("Core/{ID}/files/Prompt.md")), None);
    let on_disk = std::fs::read_to_string(store.path(&format!("Server/{ID}/files/Prompt.md")));
    assert_eq!(on_disk.unwrap(), "unfinished\n");
    assert!(store.pass(&only(ID)).held.is_empty());
    let text = store.text(&format!("Server/{ID}/files/Prompt.md"));
    assert_eq!(text.as_deref(), Some("unfinished\n"));
}

// SBY-FR-PJNA: a rename brings no new text, so it is shared. A rename with an
// edit is held.
#[test]
fn a_rename_is_shared_and_a_rename_with_an_edit_is_held() {
    let store = Store::with_draft();
    let dir = format!("Core/{ID}");
    let rename = |from: &str, to: &str| {
        let files = store.path(&format!("{dir}/files"));
        std::fs::rename(files.join(from), files.join(to)).unwrap();
        store.file(&format!(".synthesis/drafts/{dir}/draft.toml"), &format!("name = '{to}'\n"));
    };
    rename("Prompt.md", "Second.md");

    assert!(store.pass(&Shares::default()).held.is_empty());
    assert_eq!(store.text(&format!("{dir}/files/Second.md")).as_deref(), Some("base\n"));
    assert_eq!(store.text(&format!("{dir}/files/Prompt.md")), None);

    rename("Second.md", "Third.md");
    store.file(&format!(".synthesis/drafts/{dir}/files/Third.md"), "unfinished\n");
    assert_eq!(ids(&store.pass(&Shares::default())), [ID]);
    assert!(store.text(&format!("{dir}/files/Second.md")).is_some());
    assert_eq!(store.text(&format!("{dir}/files/Third.md")), None);
}

// SBY-FR-KDUW: a new image is content of the draft.
#[test]
fn a_new_image_holds_the_draft() {
    let store = Store::with_draft();
    store.file(&format!(".synthesis/drafts/Core/{ID}/assets/a.png"), "image\n");
    assert_eq!(ids(&store.pass(&Shares::default())), [ID]);
    store.pass(&only(ID));
    assert!(store.text(&format!("Core/{ID}/assets/a.png")).is_some());
}

// SBY-FR-VCTH, SBY-FR-SDKU, DHS-FR-02: a history file that the branch tracks
// leaves it, stays on disk, and does not come back with a share.
#[test]
fn a_tracked_history_file_leaves_the_branch_and_stays_on_disk() {
    let store = Store::with_draft();
    let entry = format!("Core/{ID}/history/1.snapshot");
    store.file(&format!(".synthesis/drafts/{entry}"), "old\n");
    commit_all(&store.repo()).unwrap();
    assert!(store.text(&entry).is_some());

    let pass = store.pass(&Shares::default());
    assert_eq!(pass.outcome, CommitOutcome::Committed);
    assert!(pass.held.is_empty());
    assert_eq!(store.text(&entry), None);
    assert!(store.path(&entry).exists());

    store.pass(&all());
    assert_eq!(store.text(&entry), None);
}

// DRS-FR-XPQI: a file of the author under the drafts root is in no commit.
#[test]
fn a_file_of_the_author_under_the_drafts_root_is_not_committed() {
    let store = Store::new();
    store.file(".synthesis/drafts/Core/todo.txt", "mine\n");
    assert_eq!(store.pass(&all()).outcome, CommitOutcome::Nothing);
}

// SBS-FR-PCHW: the drafts of a co-located project are found below its folder.
#[test]
fn a_co_located_project_holds_its_drafts_too() {
    let store = Store::new();
    let base = format!("apps/one/.synthesis/drafts/{ID}");
    store.file(&format!("{base}/draft.toml"), "x\n");
    store.file("apps/one/.synthesis/notes/n.toml", "note\n");
    assert_eq!(ids(&store.pass(&Shares::default())), [ID]);
    assert!(store.text("apps/one/.synthesis/notes/n.toml").is_some());
    assert!(store.pass(&only(ID)).held.is_empty());
    assert!(store.text(&format!("{base}/draft.toml")).is_some());
}

// SBY-FR-EAIK, SBY-FR-LEGR: the remote changes another draft. The merge runs,
// and the held draft stays held with its text.
#[test]
fn a_held_draft_does_not_stop_a_merge_of_other_work() {
    let store = Store::with_draft();
    let bare = add_bare_remote(&store.world.repo(), store.world.dir.path());
    assert_eq!(push_step(&store.dir, "origin", None, &book_of(&store.dir)), PushEnd::Synced);
    let theirs = format!(".synthesis/drafts/{OTHER}/draft.toml");
    colleague_pushes(&bare, store.world.dir.path(), &theirs, "theirs\n");
    store.write(&format!("Core/{ID}"), "unfinished\n");
    store.file(".synthesis/notes/n.toml", "note\n");
    fetch_branch(&store.repo(), "origin", None).unwrap();

    assert_eq!(
        join_remote(&store.repo(), "origin", &book_of(&store.dir)).unwrap(),
        JoinOutcome::Merged
    );

    assert!(store.dir.join(&theirs).exists());
    assert_eq!(ids(&store.pass(&Shares::default())), [ID]);
    let prompt = store.path(&format!("Core/{ID}/files/Prompt.md"));
    assert_eq!(std::fs::read_to_string(prompt).unwrap(), "unfinished\n");
}

// SBY-FR-LEGR: the remote changes the held draft. The branch takes it, and the text of
// the author stays on the disk.
#[test]
fn a_remote_change_of_a_held_draft_keeps_the_text_of_the_author() {
    let store = Store::with_draft();
    let bare = add_bare_remote(&store.world.repo(), store.world.dir.path());
    assert_eq!(push_step(&store.dir, "origin", None, &book_of(&store.dir)), PushEnd::Synced);
    let prompt = format!(".synthesis/drafts/Core/{ID}/files/Prompt.md");
    colleague_pushes(&bare, store.world.dir.path(), &prompt, "theirs\n");
    store.write(&format!("Core/{ID}"), "mine\n");
    fetch_branch(&store.repo(), "origin", None).unwrap();

    assert_eq!(
        join_remote(&store.repo(), "origin", &book_of(&store.dir)).unwrap(),
        JoinOutcome::FastForwarded
    );

    assert_eq!(
        store.text(&format!("Core/{ID}/files/Prompt.md")).as_deref(),
        Some(
            "theirs
"
        )
    );
    assert_eq!(ids(&store.pass(&Shares::default())), [ID]);
    assert_eq!(std::fs::read_to_string(store.dir.join(&prompt)).unwrap(), "mine\n");
}

// SBY-FR-EAIK: a fast-forward brings the work of others and keeps the held text.
#[test]
fn a_fast_forward_keeps_the_text_of_a_held_draft() {
    let store = Store::with_draft();
    let bare = add_bare_remote(&store.world.repo(), store.world.dir.path());
    assert_eq!(push_step(&store.dir, "origin", None, &book_of(&store.dir)), PushEnd::Synced);
    let theirs = format!(".synthesis/drafts/{OTHER}/draft.toml");
    colleague_pushes(&bare, store.world.dir.path(), &theirs, "theirs\n");
    store.write(&format!("Core/{ID}"), "unfinished\n");
    fetch_branch(&store.repo(), "origin", None).unwrap();

    assert_eq!(
        join_remote(&store.repo(), "origin", &book_of(&store.dir)).unwrap(),
        JoinOutcome::FastForwarded
    );

    assert!(store.dir.join(&theirs).exists());
    let prompt = format!("Core/{ID}/files/Prompt.md");
    assert_eq!(std::fs::read_to_string(store.path(&prompt)).unwrap(), "unfinished\n");
    assert_eq!(store.text(&prompt).as_deref(), Some("base\n"));
    assert_eq!(ids(&store.pass(&Shares::default())), [ID]);
}

// SBY-FR-LEGR, CFR-FR-HESI: a move by the remote takes the text of the author along. A
// deletion waits for a decision.
#[test]
fn a_remote_move_or_deletion_of_a_held_draft_loses_no_text() {
    for moved in [false, true] {
        let store = Store::with_draft();
        let bare = add_bare_remote(&store.world.repo(), store.world.dir.path());
        assert_eq!(push_step(&store.dir, "origin", None, &book_of(&store.dir)), PushEnd::Synced);
        colleague_does(&bare, store.world.dir.path(), |clone| {
            let drafts = clone.join(".synthesis/drafts");
            if moved {
                std::fs::create_dir_all(drafts.join("Server")).unwrap();
                std::fs::rename(drafts.join("Core").join(ID), drafts.join("Server").join(ID))
                    .unwrap();
            } else {
                std::fs::remove_dir_all(drafts.join("Core").join(ID)).unwrap();
            }
        });
        store.write(&format!("Core/{ID}"), "mine\n");
        fetch_branch(&store.repo(), "origin", None).unwrap();

        join_remote(&store.repo(), "origin", &book_of(&store.dir)).unwrap();

        let folder = if moved { "Server" } else { "Core" };
        let prompt = store.path(&format!("{folder}/{ID}/files/Prompt.md"));
        assert_eq!(std::fs::read_to_string(prompt).unwrap(), "mine\n");
        assert_eq!(ids(&store.pass(&Shares::default())), [ID]);
        let conflicts = book_of(&store.dir).read().unwrap().conflicts;
        assert_eq!(conflicts.len(), usize::from(!moved));
    }
}

// SBY-FR-VCTH: another machine stops tracking the history. The join keeps the
// history files of this machine.
#[test]
fn a_remote_that_stops_tracking_the_history_does_not_delete_it_here() {
    let store = Store::with_draft();
    let entry = format!("Core/{ID}/history/1.snapshot");
    store.file(&format!(".synthesis/drafts/{entry}"), "old\n");
    commit_all(&store.repo()).unwrap();
    let bare = add_bare_remote(&store.world.repo(), store.world.dir.path());
    assert_eq!(push_step(&store.dir, "origin", None, &book_of(&store.dir)), PushEnd::Synced);
    colleague_does(&bare, store.world.dir.path(), |clone| {
        std::fs::remove_file(clone.join(".synthesis/drafts").join(&entry)).unwrap();
    });
    fetch_branch(&store.repo(), "origin", None).unwrap();

    join_remote(&store.repo(), "origin", &book_of(&store.dir)).unwrap();

    assert!(store.path(&entry).exists());
    assert_eq!(store.text(&entry), None);
}

// SBY-FR-PJNA: a move with no edit is shared, and so is the deletion of an image.
#[test]
fn a_plain_move_and_the_deletion_of_an_image_need_no_share() {
    let store = Store::with_draft();
    store.file(&format!(".synthesis/drafts/Core/{ID}/assets/a.png"), "image\n");
    store.pass(&all());
    std::fs::remove_file(store.path(&format!("Core/{ID}/assets/a.png"))).unwrap();
    assert!(store.pass(&Shares::default()).held.is_empty());
    assert_eq!(store.text(&format!("Core/{ID}/assets/a.png")), None);

    std::fs::create_dir_all(store.path("Server")).unwrap();
    std::fs::rename(store.path(&format!("Core/{ID}")), store.path(&format!("Server/{ID}")))
        .unwrap();
    assert!(store.pass(&Shares::default()).held.is_empty());
    assert!(store.text(&format!("Server/{ID}/files/Prompt.md")).is_some());
    assert_eq!(store.text(&format!("Core/{ID}/files/Prompt.md")), None);
}

// SBY-FR-ZNHC: the author types between the status and the stage. The new text
// does not go in with a change that needs no share.
#[test]
fn text_that_lands_while_the_pass_runs_is_held() {
    let store = Store::with_draft();
    let repo = store.repo();
    let mut index = repo.index().unwrap();
    let dir = format!(".synthesis/drafts/Core/{ID}");
    let mut tip = Tip { dir: dir.clone(), files: BTreeMap::new() };
    for rel in [RECORD, "files/Prompt.md"] {
        let entry = index.get_path(Path::new(&format!("{dir}/{rel}")), 0).unwrap();
        tip.files.insert(rel.to_string(), entry);
    }
    let changes = BTreeMap::from([(dir.clone(), vec![(RECORD.to_string(), false)])]);
    let step = step_of(&repo, Some(&tip), &changes, false);
    assert!(!step.holds, "the change needs no share when the status is read");
    store.write(&format!("Core/{ID}"), "typed now\n");

    assert!(apply(&mut index, Some(&tip), &step).unwrap());

    let entry = index.get_path(Path::new(&format!("{dir}/files/Prompt.md")), 0).unwrap();
    assert_eq!(entry.id, tip.files["files/Prompt.md"].id);
}

// SBY-FR-ZNHC: the file of an atomic write that is about to be renamed is not
// committed.
#[test]
fn a_temporary_file_of_a_save_is_not_committed() {
    let store = Store::new();
    let name = ".n.toml.tmp.123.456";
    assert!(crate::scanning::is_atomic_tmp_name(name));
    store.file(&format!(".synthesis/notes/{name}"), "half\n");
    assert_eq!(store.pass(&all()).outcome, CommitOutcome::Nothing);
}

// SBY-FR-SCLF, SBY-FR-KDUW: the stored proof of a draft needs no share, also
// while the draft is held, and a move carries it. It takes no unfinished text
// with it, and the proof of a draft that the tip never held stays on the machine.
#[test]
fn a_stored_proof_needs_no_share_and_takes_no_text_with_it() {
    let store = Store::with_draft();
    let proof = |folder: &str, page: &str| {
        store.file(&format!(".synthesis/drafts/{folder}/proof.html"), page);
        store.file(&format!(".synthesis/drafts/{folder}/proof.toml"), "run_id = 'r'\n");
    };
    let core = format!("Core/{ID}");
    proof(&core, "first\n");
    proof(OTHER, "never shared\n");
    store.write(OTHER, "new\n");

    let pass = store.pass(&Shares::default());
    assert_eq!(ids(&pass), [OTHER], "a proof alone holds no draft");
    assert_eq!(store.text(&format!("{core}/proof.html")).as_deref(), Some("first\n"));
    assert_eq!(store.text(&format!("{OTHER}/proof.html")), None);

    store.write(&core, "unfinished\n");
    proof(&core, "second\n");
    assert_eq!(ids(&store.pass(&Shares::default())), [ID, OTHER]);
    assert_eq!(store.text(&format!("{core}/proof.html")).as_deref(), Some("second\n"));
    assert_eq!(store.text(&format!("{core}/files/Prompt.md")).as_deref(), Some("base\n"));

    std::fs::create_dir_all(store.path("Server")).unwrap();
    std::fs::rename(store.path(&core), store.path(&format!("Server/{ID}"))).unwrap();
    proof(&format!("Server/{ID}"), "third\n");
    store.pass(&Shares::default());
    assert_eq!(store.text(&format!("Server/{ID}/proof.html")).as_deref(), Some("third\n"));
    assert_eq!(store.text(&format!("Server/{ID}/files/Prompt.md")).as_deref(), Some("base\n"));
    assert_eq!(store.text(&format!("{core}/proof.html")), None);

    std::fs::remove_dir_all(store.path(&format!("Server/{ID}"))).unwrap();
    store.pass(&Shares::default());
    assert!(store.tip().keys().all(|path| !path.contains(ID)), "a delete removes the proof");
}
