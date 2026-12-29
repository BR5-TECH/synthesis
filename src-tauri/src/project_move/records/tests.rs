use super::*;
use crate::project_move::tests::{computer, copy_on, Computer};
use crate::streams::StreamStore;

impl Computer {
    /// Bring the records of `from` here. Gives what differs.
    fn take(&self, from: &Computer) -> Vec<Diverged> {
        self.take_with(from, tauri::test::mock_app().handle())
    }

    /// [`Self::take`] with the application of this side.
    fn take_with(
        &self,
        from: &Computer,
        app: &tauri::AppHandle<tauri::test::MockRuntime>,
    ) -> Vec<Diverged> {
        let contents = contents(&from.ground).unwrap();
        let unpacked = self.folder.path().canonicalize().unwrap().join("short/mv");
        let _ = std::fs::remove_dir_all(&unpacked);
        let archive = from.folder.path().canonicalize().unwrap().join("short/records");
        pack(&from.ground, &contents, &archive).unwrap();
        let carried = self.ground.short.join("records-in");
        std::fs::copy(&archive, &carried).unwrap();
        Ids::settle(&self.ground, &contents).unwrap();
        let names = open(&self.ground, &contents, &carried, &unpacked).unwrap();
        let sent = sent(&from.ground).unwrap();
        let store = git2::Repository::open(Shelves::new(&from.ground).store()).unwrap();
        let tip = store.head().unwrap().target();
        let (plan, diverged) = plan(&self.ground, &unpacked, &names, "other", tip).unwrap();
        if diverged.is_empty() {
            plan.apply(&self.ground, &unpacked, &contents).unwrap();
            let received = received(&self.ground, &unpacked, &names).unwrap();
            let agreed = note_arrival(app, &self.ground, "other", plan.agreed, received).unwrap();
            note_move(&from.ground, "other", agreed, sent).unwrap();
        }
        diverged
    }
}

const TASK: &str = "drafts/18a2a2a221a-0000-2adf9355";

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
    laptop.put("repository/memory.sqlite", "x");
    laptop.put(&format!("{TASK}/draft.toml"), "name = \"Held\"\n");
    laptop.put(&format!("{TASK}/history/h1"), "old text");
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
        (format!("{TASK}/draft.toml"), true),
        (format!("{TASK}/history/h1"), true),
        ("factory/state.json".to_string(), true),
        ("repository/embeddings.sqlite".to_string(), false),
        // MEM-FR-DXMS.
        ("repository/memory.sqlite".to_string(), true),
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
    let (task, stacks) = (format!("{TASK}/draft.toml"), "repository/stacks.toml");
    laptop.put(&task, "name = \"One\"\n");
    laptop.put(stacks, "a = 1\n");
    laptop.put("repository/comments/c.jsonl", "{\"eventId\":\"1\"}\n");
    assert_eq!(host.take(&laptop), []);
    let copy = || copy_of(&laptop.ground, vec!["other".to_string()]).unwrap();
    let changed = |ground: &Ground| only_here(ground, &[copy()]).unwrap();
    assert_eq!(changed(&host.ground), 0);
    // The other copy is gone, or it lost a task.
    assert_eq!(only_here(&host.ground, &[]).unwrap(), 3);
    let mut less = copy();
    less.records.remove(&task);
    assert_eq!(only_here(&host.ground, &[less]).unwrap(), 1);
    assert!(moved_with(&host.ground, "other") && !moved_with(&host.ground, "another"));

    host.put(&task, "name = \"Two\"\n");
    host.put("repository/comments/c.jsonl", "{\"eventId\":\"1\"}\n{\"eventId\":\"2\"}\n");
    laptop.put("repository/comments/c.jsonl", "{\"eventId\":\"1\"}\n{\"eventId\":\"3\"}\n");
    laptop.put(stacks, "a = 2\n");
    laptop.put("repository/drafts/x/publication.toml", "issue = 7\n");
    // The task and the discussion.
    assert_eq!(changed(&host.ground), 2);
    assert_eq!(laptop.take(&host), []);
    assert_eq!(laptop.get(&task).as_deref(), Some("name = \"Two\"\n"));
    assert_eq!(laptop.get(stacks).as_deref(), Some("a = 2\n"), "it changed here alone");
    assert!(laptop.get("repository/drafts/x/publication.toml").is_some(), "it is only here");
    assert_eq!(laptop.get("repository/comments/c.jsonl").unwrap().lines().count(), 3);
    assert_eq!(changed(&host.ground), 0, "the laptop has all of it, or a newer version");
    assert_eq!(host.take(&laptop), [], "the change of the laptop goes on");
    assert_eq!(host.get(stacks).as_deref(), Some("a = 2\n"));

    host.put(&task, "name = \"Three\"\n");
    laptop.put(&task, "name = \"Four\"\n");
    host.put(stacks, "a = 3\n");
    laptop.put(stacks, "a = 4\n");
    let diverged = laptop.take(&host);
    let names: Vec<_> = diverged.iter().map(|one| (one.kind.as_str(), one.name.as_str())).collect();
    assert_eq!(names, [("task", "Three"), ("record", "record of the project")]);
    assert_eq!(laptop.get(&task).as_deref(), Some("name = \"Four\"\n"));

    // A task that went away on the source, and that nobody changed here.
    host.remove(&task);
    laptop.put(&task, "name = \"Two\"\n");
    host.put(stacks, "a = 2\n");
    assert_eq!(laptop.take(&host), []);
    assert_eq!(laptop.get(&task), None);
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

// PMV-FR-RDDA, MEM-FR-XPRJ, MEM-FR-DXMS: the memory of a project belongs to the
// default agent of the computer where the project is, and a move back, or a second
// one, finds no difference that nobody made.
#[test]
fn the_memory_goes_to_the_default_agent_of_the_destination() {
    use crate::agent_memory::{core::Writer, memory_of, model as memory};
    use crate::agent_memory::{default_identity, owners_in_project, MemoryHost, StoreChoice};
    use tauri::Manager;
    let place = |name: &str| {
        let (app, author) = (tauri::test::mock_app(), tempfile::TempDir::new().unwrap());
        app.manage(crate::global_settings::GlobalSettingsStore::in_memory());
        app.manage(MemoryHost::for_test(StoreChoice::Sqlite, author.path()));
        (computer(name), app, author)
    };
    let (laptop, on_laptop, _a) = place("shop");
    let (host, on_host, _b) = place("shop-on-host");
    let roots = |of: &Computer| {
        let store = crate::fs::RootFs::for_root(Shelves::new(&of.ground).repository());
        crate::agent_conversations::OwnedRoots::new(store.clone(), store)
    };
    let task = memory::Draft {
        kind: memory::Kind::Fact,
        title: "Provider".into(),
        body: "Adyen.".into(),
        sources: Vec::new(),
        expires_at: None,
        tags: Vec::new(),
        check_at: None,
    };
    std::fs::create_dir_all(Shelves::new(&laptop.ground).repository()).unwrap();
    let own = default_identity(on_laptop.handle()).unwrap();
    memory_of(on_laptop.handle(), &own, Some(&roots(&laptop)))
        .remember(memory::Scope::Project, task, &[], &[], &Writer::author())
        .unwrap();

    let owners = |app: &tauri::App<tauri::test::MockRuntime>, of: &Computer| {
        let file = Shelves::new(&of.ground).repository().join("memory.sqlite");
        let before = std::fs::read(&file).unwrap();
        let owners = owners_in_project(app.handle(), &roots(of)).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), before, "the move gave it already");
        assert_eq!(owners, [default_identity(app.handle()).unwrap()]);
    };
    let take = |to: &Computer, from: &Computer, app: &tauri::App<tauri::test::MockRuntime>| {
        assert_eq!(to.take_with(from, app.handle()), []);
        owners(app, to);
    };
    take(&host, &laptop, &on_host);
    assert_ne!(default_identity(on_host.handle()), default_identity(on_laptop.handle()));
    let known = |app: &tauri::App<tauri::test::MockRuntime>, of: &Computer| {
        let own = default_identity(app.handle()).unwrap();
        memory_of(app.handle(), &own, Some(&roots(of)))
    };
    // Opened for each use, because a move puts another file in its place.
    let here = || known(&on_laptop, &laptop);
    let entry = || here().list(memory::Scope::Project, None, None).unwrap().remove(0).entry;
    // Nobody changed it: the way back, and the same way again.
    take(&laptop, &host, &on_laptop);
    take(&host, &laptop, &on_host);
    // The laptop goes on, and the host did nothing: one time to the host, and one
    // time while the laptop takes the project back.
    here().pin(&entry().id, true).unwrap();
    take(&host, &laptop, &on_host);
    here().pin(&entry().id, false).unwrap();
    take(&laptop, &host, &on_laptop);
    assert!(!entry().pinned, "the newer version stays");
    // The host goes on.
    take(&host, &laptop, &on_host);
    known(&on_host, &host).pin(&entry().id, true).unwrap();
    take(&laptop, &host, &on_laptop);
    assert!(entry().pinned);
    // Both changed, and nothing is overwritten.
    here().pin(&entry().id, false).unwrap();
    known(&on_host, &host).pin(&entry().id, false).unwrap();
    known(&on_host, &host).confirm(&entry().id, None, &Writer::author()).unwrap();
    assert_eq!(laptop.take_with(&host, on_laptop.handle()).len(), 1);
}
