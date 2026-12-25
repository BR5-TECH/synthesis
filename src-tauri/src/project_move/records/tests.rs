use super::*;
use crate::streams::StreamStore;

/// One computer with the project.
struct Computer {
    folder: tempfile::TempDir,
    ground: Ground,
}

fn computer(name: &str) -> Computer {
    copy_on(tempfile::tempdir().unwrap(), name)
}

fn copy_on(folder: tempfile::TempDir, name: &str) -> Computer {
    let root = folder.path().canonicalize().unwrap();
    let anchor = root.join(name);
    for made in [anchor.clone(), root.join("short"), root.join("data")] {
        std::fs::create_dir_all(made).unwrap();
    }
    let repo = git2::Repository::init(&anchor).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "A").unwrap();
    config.set_str("user.email", "a@example.com").unwrap();
    std::fs::write(anchor.join("spec.md"), "# Spec").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("spec.md")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let by = repo.signature().unwrap();
    repo.commit(Some("HEAD"), &by, &by, "x", &tree, &[]).unwrap();
    crate::synthesis_store::repo::create_orphan_branch(&repo).unwrap();
    let ground =
        Ground::at(&anchor, Path::new(""), &root.join("short"), &root.join("data")).unwrap();
    let store = Shelves::new(&ground).store();
    crate::synthesis_store::repo::ensure_worktree(&ground.fs, &repo, &store).unwrap();
    Computer { folder, ground }
}

impl Computer {
    fn put(&self, name: &str, text: &str) {
        let path = Shelves::new(&self.ground).path(name).unwrap();
        self.ground.fs.write_text_atomic(path, text).unwrap();
    }

    fn get(&self, name: &str) -> Option<String> {
        let path = Shelves::new(&self.ground).path(name).unwrap();
        self.ground.fs.read_text(path).ok()
    }

    fn remove(&self, name: &str) {
        std::fs::remove_file(Shelves::new(&self.ground).path(name).unwrap()).unwrap();
    }

    /// Bring the records of `from` here. Gives what differs.
    fn take(&self, from: &Computer) -> Vec<Diverged> {
        let contents = contents(&from.ground).unwrap();
        let unpacked = self.folder.path().canonicalize().unwrap().join("short/mv");
        let _ = std::fs::remove_dir_all(&unpacked);
        let archive = from.folder.path().canonicalize().unwrap().join("short/records");
        pack(&from.ground, &contents, &archive).unwrap();
        let carried = self.ground.short.join("records-in");
        std::fs::copy(&archive, &carried).unwrap();
        Ids::settle(&self.ground, &contents).unwrap();
        let names = open(&self.ground, &contents, &carried, &unpacked).unwrap();
        let (plan, diverged) = plan(&self.ground, &unpacked, &names, "other").unwrap();
        if diverged.is_empty() {
            plan.apply(&self.ground, &unpacked, &contents).unwrap();
            note_move(&self.ground, "other", plan.agreed.clone()).unwrap();
            note_move(&from.ground, "other", plan.agreed).unwrap();
        }
        diverged
    }
}

const DRAFT: &str = "drafts/18a2a2a221a-0000-2adf9355";

// PMV-FR-OMFV, PMV-FR-TRHG, PMV-FR-WVFH, PMV-FR-NEVP: the records arrive with the
// paths of the destination, and what belongs to the source as a computer stays.
#[test]
fn the_records_arrive_with_the_paths_of_the_destination() {
    let (laptop, host) = (computer("shop"), computer("shop-on-host"));
    let place = |computer: &Computer| computer.ground.key();
    let copies = StreamStore::new(laptop.ground.short.clone());
    std::fs::create_dir_all(copies.worktree("wa1")).unwrap();
    let stream = format!(
        "id = \"wa1\"\nprojectKey = \"{}\"\nname = \"S\"\nbranch = \"synthesis-work/stream/s\"\nworktreePath = \"{}\"\nbaseBranch = \"main\"\nbaseRevision = \"\"\ncreatedAt = \"\"\n",
        place(&laptop),
        copies.worktree("wa1").display(),
    );
    laptop.put("streams/wa1.toml", &stream);
    laptop.put("repository/comments/one.jsonl", "{\"eventId\":\"1\"}\n");
    laptop.put("repository/embeddings.sqlite", "x");
    laptop.put(&format!("{DRAFT}/draft.toml"), "name = \"Held\"\n");
    laptop.put(&format!("{DRAFT}/history/h1"), "old text");
    laptop.put("factory/state.json", "{}");
    laptop.put("local/local.toml", "docker_in_docker = true\n[changes_panel]\nmode = \"a\"\n");
    let spec = document_id(&laptop.ground, "spec.md");
    laptop.put(&format!("repository/comments/documents/{spec}/discussion.jsonl"), "{}\n");
    let base = StoreBase::new(laptop.ground.short.clone());
    let queue: QueueIndex = serde_json::from_value(serde_json::json!({
        "projectKey": place(&laptop),
        "runs": [{ "runId": "g1", "streamId": "wa1", "draftId": "d", "state": "completed" }],
    }))
    .unwrap();
    crate::graduation::write_queue_index(&laptop.ground.fs, &base, &queue).unwrap();
    let run = format!("id = \"g1\"\nprojectKey = \"{}\"\n[remote]\nx = 1\n", place(&laptop));
    laptop.put("runs/g1/run.toml", &run);
    laptop.put("runs/g1/logs/activity.jsonl", &format!("{{\"at\":\"{}\"}}\n", place(&laptop)));
    laptop.put("runs/g1/mw/file", "a working copy");

    assert_eq!(host.take(&laptop), []);

    let stream: toml::Table = toml::from_str(&host.get("streams/wa1.toml").unwrap()).unwrap();
    let copies = StreamStore::new(host.ground.short.clone());
    assert_eq!(stream["projectKey"].as_str(), Some(place(&host).as_str()));
    assert_eq!(stream["worktreePath"].as_str(), copies.worktree("wa1").to_str());
    let run: toml::Table = toml::from_str(&host.get("runs/g1/run.toml").unwrap()).unwrap();
    assert_eq!(run["projectKey"].as_str(), Some(place(&host).as_str()));
    assert!(!run.contains_key("remote"));
    let log = host.get("runs/g1/logs/activity.jsonl").unwrap();
    assert!(log.contains(&place(&laptop)), "a log keeps its text");
    let own = document_id(&host.ground, "spec.md");
    for (name, there) in [
        ("repository/comments/one.jsonl".to_string(), true),
        (format!("repository/comments/documents/{own}/discussion.jsonl"), true),
        (format!("{DRAFT}/draft.toml"), true),
        (format!("{DRAFT}/history/h1"), true),
        ("factory/state.json".to_string(), true),
        ("repository/embeddings.sqlite".to_string(), false),
        ("runs/g1/mw/file".to_string(), false),
    ] {
        assert_eq!(host.get(&name).is_some(), there, "{name}");
    }
    let local = host.get("local/local.toml").unwrap();
    assert!(local.contains("changes_panel") && !local.contains("docker_in_docker"), "{local}");
    let queue = queue_of(&host.ground).unwrap();
    assert_eq!((queue.project_key, queue.runs.len()), (place(&host), 1));
}

// PMV-FR-VTYE: the store of a computer holds the streams of all its projects, so a
// second copy takes no stream from the first one, and its way back finds them.
#[test]
fn a_second_copy_has_streams_of_its_own() {
    let laptop = computer("shop");
    let copies = StreamStore::new(laptop.ground.short.clone());
    let record = format!(
        "id = \"wa1\"\nprojectKey = \"{}\"\nname = \"S\"\nbranch = \"b\"\nworktreePath = \"{}\"\nbaseBranch = \"main\"\nbaseRevision = \"\"\ncreatedAt = \"\"\n",
        laptop.ground.key(),
        copies.worktree("wa1").display(),
    );
    laptop.put("streams/wa1.toml", &record);
    std::fs::create_dir_all(copies.worktree("wa1")).unwrap();
    laptop.put("repository/changes/wa1/x/split.toml", "stream = \"wa1\"\n");

    let first = computer("shop");
    assert_eq!(first.take(&laptop), []);
    let second = copy_on(first.folder, "shop-2");
    assert_eq!(second.take(&laptop), []);
    let copies = StreamStore::new(second.ground.short.clone());
    let all = |ground: &Ground| crate::streams::streams_of(&ground.fs, &copies, &ground.key());
    assert_eq!(all(&first.ground)[0].id, "wa1");
    let own = all(&second.ground).remove(0).id;
    assert_ne!(own, "wa1");
    let split = Shelves::folder_of(&second.ground).join(format!("changes/{own}/x/split.toml"));
    assert_eq!(std::fs::read_to_string(split).unwrap(), format!("stream = \"{own}\"\n"));

    std::fs::create_dir_all(copies.worktree(&own)).unwrap();
    assert_eq!(laptop.take(&second), []);
    let copies = StreamStore::new(laptop.ground.short.clone());
    let back = crate::streams::streams_of(&laptop.ground.fs, &copies, &laptop.ground.key());
    assert_eq!(back.iter().map(|stream| stream.id.as_str()).collect::<Vec<_>>(), ["wa1"]);
}

// PMV-FR-MUGP, PMV-FR-CFOI, PMV-FR-HYBO: on the way back, a change of one side
// counts, and a change of both sides stops the move and changes nothing. CLH-FR-CDLH,
// PMV-FR-EMHX: a side knows its new work and the other side.
#[test]
fn a_second_move_knows_which_side_changed() {
    let (laptop, host) = (computer("shop"), computer("shop"));
    let (draft, stacks) = (format!("{DRAFT}/draft.toml"), "repository/stacks.toml");
    laptop.put(&draft, "name = \"One\"\n");
    laptop.put(stacks, "a = 1\n");
    laptop.put("repository/comments/c.jsonl", "{\"eventId\":\"1\"}\n");
    assert_eq!(host.take(&laptop), []);
    assert_eq!(changed_after_last_move(&host.ground).unwrap(), 0);
    assert!(moved_with(&host.ground, "other") && !moved_with(&host.ground, "another"));

    host.put(&draft, "name = \"Two\"\n");
    host.put("repository/comments/c.jsonl", "{\"eventId\":\"1\"}\n{\"eventId\":\"2\"}\n");
    laptop.put("repository/comments/c.jsonl", "{\"eventId\":\"1\"}\n{\"eventId\":\"3\"}\n");
    laptop.put(stacks, "a = 2\n");
    laptop.put("repository/drafts/x/publication.toml", "issue = 7\n");
    // The draft and the discussion.
    assert_eq!(changed_after_last_move(&host.ground).unwrap(), 2);
    assert_eq!(laptop.take(&host), []);
    assert_eq!(laptop.get(&draft).as_deref(), Some("name = \"Two\"\n"));
    assert_eq!(laptop.get(stacks).as_deref(), Some("a = 2\n"), "it changed here alone");
    assert!(laptop.get("repository/drafts/x/publication.toml").is_some(), "it is only here");
    assert_eq!(laptop.get("repository/comments/c.jsonl").unwrap().lines().count(), 3);

    host.put(&draft, "name = \"Three\"\n");
    laptop.put(&draft, "name = \"Four\"\n");
    host.put(stacks, "a = 3\n");
    let diverged = laptop.take(&host);
    let names: Vec<_> = diverged.iter().map(|one| (one.kind.as_str(), one.name.as_str())).collect();
    assert_eq!(names, [("draft", "Three"), ("record", "record of the project")]);
    assert_eq!(laptop.get(&draft).as_deref(), Some("name = \"Four\"\n"));

    // A draft that went away on the source, and that nobody changed here.
    host.remove(&draft);
    laptop.put(&draft, "name = \"Two\"\n");
    host.put(stacks, "a = 2\n");
    assert_eq!(laptop.take(&host), []);
    assert_eq!(laptop.get(&draft), None);
}

// PMV-FR-CWJQ: the other side is another computer, so a name that leaves its folder
// is refused.
#[test]
fn a_name_of_the_archive_stays_in_its_folder() {
    let computer = computer("shop");
    let shelves = Shelves::new(&computer.ground);
    for (name, good) in [
        ("repository/comments/a.jsonl", true),
        ("repository/../x", false),
        ("drafts/.git/config", false),
        ("local//x", false),
        ("other/x", false),
        ("runs/g1/..\\x", false),
        ("x", false),
    ] {
        assert_eq!(shelves.path(name).is_some(), good, "{name}");
    }
}
