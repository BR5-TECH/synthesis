use super::*;
use crate::graduation::QueueIndexEntry;
use crate::project_move::tests::{computer, Computer};
use crate::project_settings::factory_settings::{save_factory_settings_to, FactorySettingsRecord};
use crate::streams::StreamStore;

fn found(computer: &Computer) -> Vec<(String, Option<usize>, Option<String>)> {
    let anchor = computer.ground.anchor.clone();
    let blockers = check(&computer.ground, &anchor, None).blockers;
    blockers.into_iter().map(|one| (one.kind, one.count, one.title)).collect()
}

fn write(path: PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

// PMV-FR-TUSX: a run that did not end is a blocker, and one whose work is done goes
// along.
#[test]
fn a_run_that_did_not_end_stops_the_move() {
    use GraduationRunState as State;
    for (state, work_done, kind) in [
        (State::Queued, false, Some("run")),
        (State::Working, false, Some("run")),
        (State::AwaitingAuthor, false, Some("run_waits")),
        (State::Completed, false, None),
        (State::Waiting, false, None),
        (State::AwaitingAuthor, true, None),
    ] {
        let computer = computer("shop");
        let run =
            QueueIndexEntry { run_id: "g1".to_string(), state, work_done, ..Default::default() };
        let queue = QueueIndex { project_key: computer.ground.key(), runs: vec![run] };
        let base = StoreBase::new(computer.ground.short.clone());
        crate::graduation::write_queue_index(&computer.ground.fs, &base, &queue).unwrap();
        let kinds: Vec<_> = found(&computer).into_iter().map(|(kind, ..)| kind).collect();
        assert_eq!(kinds, Vec::from_iter(kind), "{state:?} {work_done}");
    }
}

// PMV-FR-TUSX: a Factory that starts work by itself is a blocker until its author
// pauses it.
#[test]
fn a_factory_that_starts_work_stops_the_move() {
    let computer = computer("shop");
    // The shared settings are on the branch of the drafts.
    let store = Shelves::new(&computer.ground).store();
    let root = RootFs::new(store, computer.ground.fs.clone());
    let record = FactorySettingsRecord { autonomy: AutonomyLevel::NextGate, ..Default::default() };
    save_factory_settings_to(&root, &record).unwrap();
    assert_eq!(found(&computer)[0].0, "factory");
    computer.put(
        "factory/state.json",
        r#"{ "pause": { "reason": "author", "at": "2026-01-01T00:00:00Z" } }"#,
    );
    assert!(found(&computer).iter().all(|(kind, ..)| kind != "factory"));
}

// PMV-FR-CQNT: each place with work that is not committed, and a Git operation that
// did not end.
#[test]
fn work_that_is_not_committed_stops_the_move() {
    let computer = computer("shop");
    let anchor = computer.ground.anchor.clone();
    assert_eq!(found(&computer), []);

    let repo = Repository::open(&anchor).unwrap();
    let copies = StreamStore::new(computer.ground.short.clone());
    let copy = copies.worktree("wa1");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    repo.worktree("wa1", &copy, None).unwrap();
    computer.put(
        "streams/wa1.toml",
        &format!(
            "id = \"wa1\"\nprojectKey = \"{}\"\nname = \"S\"\nbranch = \"synthesis-work/stream/login\"\nworktreePath = \"{}\"\nbaseBranch = \"main\"\nbaseRevision = \"\"\ncreatedAt = \"\"\n",
            computer.ground.key(),
            copy.display(),
        ),
    );
    write(copy.join("new.txt"), "x");
    let of_stream = ("uncommitted".to_string(), Some(1), Some("login".to_string()));
    assert_eq!(found(&computer), [of_stream]);
    std::fs::remove_file(copy.join("new.txt")).unwrap();

    write(anchor.join("one.txt"), "x");
    write(anchor.join("two.txt"), "x");
    assert_eq!(found(&computer), [("uncommitted".to_string(), Some(2), None)]);
    std::fs::remove_file(anchor.join("one.txt")).unwrap();
    std::fs::remove_file(anchor.join("two.txt")).unwrap();

    let head = repo.head().unwrap().peel_to_commit().unwrap().id().to_string();
    write(repo.path().join("MERGE_HEAD"), &head);
    assert_eq!(found(&computer), [("git_operation".to_string(), None, None)]);
    std::fs::remove_file(repo.path().join("MERGE_HEAD")).unwrap();

    let store = Repository::open(Shelves::new(&computer.ground).store()).unwrap();
    write(store.path().join("MERGE_HEAD"), &head);
    assert_eq!(found(&computer), [("drafts_conflict".to_string(), None, None)]);
}

// PMV-FR-CQNT: with no repository or no commit there is nothing that can go.
#[test]
fn a_folder_with_no_commit_does_not_move() {
    let computer = computer("shop");
    let folder = computer.ground.anchor.with_file_name("plain");
    std::fs::create_dir_all(&folder).unwrap();
    let kind = || {
        let ground =
            Ground::at(&folder, Path::new(""), &computer.ground.short, &computer.ground.data);
        check(&ground.unwrap(), &folder, None).blockers.remove(0).kind
    };
    assert_eq!(kind(), "not_git");
    Repository::init(&folder).unwrap();
    assert_eq!(kind(), "no_commit");
}

// PMV-FR-AXCP: what stays is named and stops nothing.
#[test]
fn what_stays_is_named() {
    let computer = computer("shop");
    let anchor = computer.ground.anchor.clone();
    let mut repo = Repository::open(&anchor).unwrap();
    write(repo.path().join("info/exclude"), ".env\nbuild/\n");
    write(anchor.join(".env"), "x");
    write(anchor.join("build/a"), "x");
    write(anchor.join("spec.md"), "# Other");
    let by = repo.signature().unwrap();
    repo.stash_save(&by, "later", None).unwrap();
    let other = anchor.with_file_name("other");
    repo.worktree("other", &other, None).unwrap();
    write(other.join("new.txt"), "x");

    let check = check(&computer.ground, &anchor, None);
    assert_eq!(check.blockers, []);
    let stays: Vec<_> =
        check.stays.iter().map(|one| (one.kind.as_str(), one.count, one.names.len())).collect();
    assert_eq!(
        stays,
        [("ignored", Some(2), 2), ("stash", Some(1), 0), ("other_worktree", Some(1), 0)]
    );
    assert_eq!(check.stays[0].names, [".env", "build/"]);
}
