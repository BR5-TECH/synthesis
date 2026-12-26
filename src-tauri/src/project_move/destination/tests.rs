use super::*;
use crate::project_move::tests::{computer, Computer};

fn shelf(computer: &Computer, id: &str) -> Shelf {
    Shelf::open(&computer.ground.short, id).unwrap()
}

// PMV-FR-NTAL, PMV-FR-GSXS: a try goes on in the folder that it made. A project that
// the move completed belongs to the author, also where the answer was lost, so a
// later move with the same id neither resets nor removes it.
#[test]
fn a_completed_project_is_no_folder_of_a_move() {
    let computer = computer("shop");
    let shelf = shelf(&computer, "a1");
    let path = computer.ground.key();
    assert_eq!(begun(&shelf), None);
    let place = Place { path: path.clone(), made: true, ..Default::default() };
    note(&shelf, &place).unwrap();
    assert_eq!(begun(&shelf), Some(place.clone()));

    note(&shelf, &Place { done: true, ..place }).unwrap();
    assert_eq!(begun(&shelf), None);
    drop_place(&shelf);
    assert!(Path::new(&path).join("spec.md").exists());
}

// PMV-FR-INMO, PMV-FR-GSXS: a project whose folder is gone can still have its
// discussions, so a move does not take that name.
#[test]
fn a_name_with_old_records_is_in_use() {
    let computer = computer("shop");
    let Ground { anchor, short, data, .. } = &computer.ground;
    computer.put("repository/comments/a.jsonl", "{}\n");
    std::fs::remove_dir_all(anchor).unwrap();
    assert!(has_records(anchor, short, data));
    assert!(!has_records(&anchor.with_file_name("shop-2"), short, data));
}

// PMV-FR-CWJQ: a name of the other side that leaves the project is refused before the
// first use.
#[test]
fn a_manifest_names_nothing_outside_the_project() {
    let commit = "1".repeat(40);
    let code = |path: &str| Code {
        path: path.to_string(),
        refs: [("refs/heads/main".to_string(), commit.clone())].into(),
        head: "refs/heads/main".to_string(),
        ..Default::default()
    };
    let manifest = |change: &dyn Fn(&mut Manifest)| {
        let mut manifest =
            Manifest { code: vec![code(""), code("libs/one")], ..Default::default() };
        manifest.contents.streams = vec![records::Stream { id: "wa1".into(), branch: "b".into() }];
        change(&mut manifest);
        manifest.check().is_ok()
    };
    assert!(manifest(&|_| ()));
    assert!(manifest(&|m| m.offset = "apps/web".into()));
    assert!(manifest(&|m| m.code[0].head = commit.clone()));
    for path in ["../other", "/work/other", "a/../../b", "a//b", ".git/modules/x", "a\\b", "", "."]
    {
        assert!(!manifest(&|m| m.code[1].path = path.into()), "submodule {path:?}");
        let is_whole = path.is_empty();
        assert_eq!(manifest(&|m| m.offset = path.into()), is_whole, "content root {path:?}");
    }
    for name in ["HEAD", "refs/remotes/origin/main", "refs/heads/../../config", "refs/heads/a b"] {
        assert!(!manifest(&|m| drop(m.code[0].refs.insert(name.into(), commit.clone()))), "{name}");
        assert!(!manifest(&|m| m.code[0].head = name.into()), "{name}");
    }
    for id in ["", "../x", "a/b"] {
        assert!(!manifest(&|m| m.contents.streams[0].id = id.into()), "{id:?}");
    }
    assert!(!manifest(&|m| m.code.clear()));
}

/// A commit on the branch of the drafts.
fn share(computer: &Computer, name: &str, text: &str) {
    let path = Shelves::new(&computer.ground).path(name).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    commit(computer, name);
}

/// Commit a draft as it is now, or its removal.
fn commit(computer: &Computer, name: &str) {
    let path = Shelves::new(&computer.ground).path(name).unwrap();
    let hidden = Repository::open(Shelves::new(&computer.ground).store()).unwrap();
    let workdir = crate::changes::canonicalize_lenient(hidden.workdir().unwrap());
    let path = crate::changes::canonicalize_lenient(&path);
    let mut index = hidden.index().unwrap();
    let file = path.strip_prefix(workdir).unwrap();
    match path.exists() {
        true => index.add_path(file).unwrap(),
        false => index.remove_path(file).unwrap(),
    }
    index.write().unwrap();
    let tree = hidden.find_tree(index.write_tree().unwrap()).unwrap();
    let by = git2::Signature::now("A", "a@example.com").unwrap();
    let parent = hidden.head().unwrap().peel_to_commit().unwrap();
    hidden.commit(Some("HEAD"), &by, &by, "x", &tree, &[&parent]).unwrap();
}

/// A second computer whose drafts have the same first commit.
fn pair() -> (Computer, Computer) {
    let (source, target) = (computer("shop"), computer("shop"));
    share(&source, ONE, "name = \"One\"\n");
    bring(&source, &target).unwrap();
    (source, target)
}

/// Bring the branch of the drafts, as a move does. Gives what differs.
fn bring(source: &Computer, target: &Computer) -> Result<(), Diverged> {
    bring_with(source, target, &[])
}

fn bring_with(source: &Computer, target: &Computer, names: &[String]) -> Result<(), Diverged> {
    let from = Repository::open(&source.ground.anchor).unwrap();
    let to = Repository::open(&target.ground.anchor).unwrap();
    let project = code::describe(&from, &from, "").unwrap();
    let pack = target.ground.short.join("pack");
    let fs = &target.ground.fs;
    let _ = std::fs::remove_file(&pack);
    if code::pack(&from, &project, &code::haves(&to).unwrap(), fs, &pack).unwrap() {
        code::receive(&to, fs, &pack).unwrap();
    }
    if let Some(differs) = drafts_differ(&to, &target.ground, &project, "other").unwrap() {
        return Err(differs);
    }
    join_drafts(&to, &target.ground, &project, "other", names).unwrap();
    Ok(())
}

/// Bring the branch and the archive, in the order of a move.
fn move_drafts(source: &Computer, target: &Computer) {
    let contents = records::contents(&source.ground).unwrap();
    let archive = target.ground.short.join("records");
    let _ = std::fs::remove_file(&archive);
    let packed = source.ground.short.join("records-out");
    records::pack(&source.ground, &contents, &packed).unwrap();
    std::fs::copy(&packed, &archive).unwrap();
    let unpacked = target.ground.short.join("unpacked");
    let _ = std::fs::remove_dir_all(&unpacked);
    let ground = &target.ground;
    let names = records::open(ground, &contents, &archive, &unpacked).unwrap();
    let from = Repository::open(&source.ground.anchor).unwrap();
    let tip = drafts::repo::local_tip(&from);
    let sent = records::sent(&source.ground).unwrap();
    for is_joined in [false, true] {
        if is_joined {
            bring_with(source, target, &names).unwrap();
        }
        let (plan, differs) = records::plan(ground, &unpacked, &names, "other", tip).unwrap();
        assert_eq!(differs, [], "{} after the branch: {is_joined}", target.ground.key());
        if is_joined {
            plan.apply(ground, &unpacked, &contents).unwrap();
            let received = records::received(ground, &unpacked, &names).unwrap();
            records::note_move(ground, "other", plan.agreed.clone(), received).unwrap();
            records::note_move(&source.ground, "other", plan.agreed, sent.clone()).unwrap();
        }
    }
}

// CLH-FR-CDLH: the laptop went on after a move back, with a commit and a shared draft.
// The host still has the versions from before, and these are not only there.
#[test]
fn a_laptop_that_went_on_still_has_the_older_work() {
    let (laptop, host) = (computer("shop"), computer("shop"));
    share(&laptop, TWO, "x");
    laptop.put(ONE, "One");
    move_drafts(&laptop, &host);
    let before = Repository::open(&laptop.ground.anchor).unwrap();
    let before = drafts::repo::local_tip(&before).unwrap().to_string();
    share(&laptop, ONE, "Two");
    let copy = records::copy_of(&laptop.ground, vec!["other".to_string()]).unwrap();
    assert!(copy.commits.contains(&before));
    assert_eq!(records::only_here(&host.ground, &[copy]).unwrap(), 0);
}

// PMV-FR-HYBO, PMV-FR-MUGP: a draft that went to a host and was shared there comes
// back with the branch. No move takes that for a removal.
#[test]
fn a_draft_that_was_shared_after_a_move_stays() {
    type Work = fn(&Computer);
    let cases: [(&str, Work, Option<&str>); 6] = [
        ("shared as it was", |host| commit(host, ONE), Some("One")),
        ("shared with a change", |host| share(host, ONE, "Two"), Some("Two")),
        ("changed", |host| host.put(ONE, "Two"), Some("Two")),
        (
            "shared, then changed",
            |host| {
                share(host, ONE, "Two");
                host.put(ONE, "Three");
            },
            Some("Three"),
        ),
        ("removed", |host| host.remove(ONE), None),
        (
            "shared, then removed",
            |host| {
                commit(host, ONE);
                host.remove(ONE);
                commit(host, ONE);
            },
            None,
        ),
    ];
    for (name, work, expected) in cases {
        // The drafts of both sides have no common draft yet.
        let (laptop, host) = (computer("shop"), computer("shop"));
        share(&laptop, TWO, "x");
        laptop.put(ONE, "One");
        move_drafts(&laptop, &host);
        assert_eq!(host.get(ONE).as_deref(), Some("One"), "{name}");
        work(&host);
        move_drafts(&host, &laptop);
        assert_eq!(laptop.get(ONE).as_deref(), expected, "{name}");
        assert_eq!(laptop.get(TWO).as_deref(), Some("x"), "{name}");
        // The next move to the host changes nothing more.
        move_drafts(&laptop, &host);
        assert_eq!(host.get(ONE).as_deref(), expected, "{name}");
    }
}

const ONE: &str = "drafts/18a2a2a221a-0000-2adf9355/draft.toml";
const TWO: &str = "drafts/28a2a2a221a-0000-2adf9355/draft.toml";

// PMV-FR-MUGP, PMV-FR-CFOI: the shared drafts of both sides join. The same draft with
// two texts stops the move, also where one text is not shared yet, and changes
// nothing.
#[test]
fn shared_drafts_join_or_stop_the_move() {
    let (source, target) = pair();
    share(&source, TWO, "name = \"Two\"\n");
    share(&target, "drafts/38a2a2a221a-0000-2adf9355/draft.toml", "name = \"Three\"\n");
    bring(&source, &target).unwrap();
    assert_eq!(target.get(TWO).as_deref(), Some("name = \"Two\"\n"));
    assert!(target.get("drafts/38a2a2a221a-0000-2adf9355/draft.toml").is_some());
    assert_eq!(target.get(ONE).as_deref(), Some("name = \"One\"\n"));

    for is_shared in [true, false] {
        let (source, target) = pair();
        share(&source, ONE, "name = \"There\"\n");
        match is_shared {
            true => share(&target, ONE, "name = \"Here\"\n"),
            false => target.put(ONE, "name = \"Here\"\n"),
        }
        let repo = Repository::open(&target.ground.anchor).unwrap();
        let tip = drafts::repo::local_tip(&repo);
        assert_eq!(bring(&source, &target).unwrap_err().kind, "drafts", "{is_shared}");
        assert_eq!(target.get(ONE).as_deref(), Some("name = \"Here\"\n"));
        assert_eq!(drafts::repo::local_tip(&repo), tip);
    }
}

// PMV-FR-TRHG: the settings arrive without what this computer does not have, and the
// author reads what to do again.
#[test]
fn the_settings_leave_out_what_is_not_there() {
    let computer = computer("shop");
    let store = GlobalSettingsStore::in_memory();
    let ground = &computer.ground;
    let root = RootFs::new(ground.anchor.clone(), ground.fs.clone());
    use crate::project_settings::executor_pool::{
        load_executor_pool_from, write_executor_pool_to, ExecutorPool, PoolMember,
    };
    let pool = ExecutorPool { executors: vec![PoolMember::provider("gone")], ..Default::default() };
    write_executor_pool_to(&root, &pool).unwrap();
    let settings = store.project_slot(&ground.key()).unwrap();
    let mut manifest = Manifest { settings, ..Default::default() };
    manifest.settings["githubTokenId"] = "t9".into();
    manifest.settings["mcpTrust"] = serde_json::json!({ "a": "1", "b": "2" });
    let left = settle_settings(&store, ground, &manifest).unwrap();
    let left: Vec<_> = left.iter().map(|one| (one.name.as_str(), one.reason.as_str())).collect();
    let expected = [
        ("GitHub token", "token_not_there"),
        ("2", "mcp_needs_trust"),
        ("1", "executor_not_there"),
    ];
    assert_eq!(left, expected);
    assert_eq!(load_executor_pool_from(&root), ExecutorPool::default(), "this machine is left");
    let slot = store.project_slot(&ground.key()).unwrap();
    assert!(slot["githubTokenId"].is_null(), "{slot}");
    assert!(slot["mcpTrust"].as_object().is_none_or(|trust| trust.is_empty()), "{slot}");
}

// PMV-FR-DGKE: a host with a token reaches an SSH remote over HTTPS.
#[test]
fn an_ssh_remote_has_an_https_form() {
    for (url, https) in [
        ("git@github.com:a/b.git", Some("https://github.com/a/b.git")),
        ("ssh://git@github.com/a/b.git", Some("https://github.com/a/b.git")),
        ("https://github.com/a/b.git", Some("https://github.com/a/b.git")),
        ("file:///work/b", None),
    ] {
        assert_eq!(https_of(url).as_deref(), https, "{url}");
    }
}
