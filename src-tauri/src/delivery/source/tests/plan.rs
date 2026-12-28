//! The tests of the plan file (`DSR-delivery-source.md` DSR-FR-KKTH): its import, the
//! plan of an older version, and its save (`PST-project-storage.md` PST-FR-BTJK,
//! PST-FR-HQXB).

use serde_json::json;
use tauri::Manager as _;

use super::super::*;
use crate::artifacts::{OthersChange, SaveResult};
use crate::delivery::github::tests::fake::*;
use crate::delivery::machine_state::{
    load_layout, read_publish_journal, save_layout, write_publish_journal, DeliveryLayout,
    LayoutEntry, PublishJournal,
};
use crate::delivery::plan_file::PlanMoved;
use crate::delivery::plan_watch::PlanWatcher;
use crate::delivery::settings::MappedKind;
use crate::flow_validation::model::parse_valid;

const FLOW: &str = ".synthesis/plan.flow";

fn flow_body() -> String {
    json!({ "version": 3, "name": "Delivery", "edges": [], "items": [
        { "id": "t1", "kind": "task", "name": "First" }
    ] })
    .to_string()
}

fn layout_of(item: &str) -> DeliveryLayout {
    let mut layout = DeliveryLayout::default();
    let entry = LayoutEntry { collapsed: Some(true), ..Default::default() };
    layout.items.insert(item.into(), entry);
    layout
}

fn plan_layout(h: &Harness) -> DeliveryLayout {
    let scope = format!("flow:{FLOW}");
    load_layout(&h.handle(), &crate::logging::BUFFER, &h.machine_store(), &scope).unwrap()
}

/// Give the project a storage root of its own, and return the path of its plan.
fn mount_store(h: &Harness) -> std::path::PathBuf {
    let store = h.machine_store().path().join("synthesis-root");
    std::fs::create_dir_all(store.join(".synthesis")).unwrap();
    h.app.state::<crate::project::ProjectState>().set_store_root(Some(store.clone()));
    store.join(FLOW)
}

/// The save command of the canvas.
fn save<R: Runtime>(
    app: &AppHandle<R>,
    body: &str,
    stream: Option<&str>,
    base: Option<&str>,
) -> Result<SaveResult, String> {
    tauri::async_runtime::block_on(crate::artifacts::save_artifact_contents(
        app.clone(),
        FLOW.into(),
        body.into(),
        stream.map(str::to_string),
        base.map(str::to_string),
        Default::default(),
    ))
}

/// DSR-FR-NFFP, DSR-FR-ORCL: the choice `file` makes an empty plan where there is
/// none. An import copies a Flow file with its layout, replaces the plan, and keeps
/// the file.
#[test]
fn a_file_choice_makes_or_imports_the_plan() {
    let h = Harness::new();
    let app = h.handle();
    let choose = |import_from: Option<&str>| {
        let source =
            import_from.map_or_else(DeliverySourceChoice::plan, DeliverySourceChoice::import);
        set_settings_impl(&app, DeliverySettings { source, ..Default::default() }).unwrap()
    };
    assert_eq!(choose(None).source, DeliverySourceChoice::plan());
    assert_eq!(h.read(FLOW), "");

    h.write("plans/a.flow", &flow_body());
    let layout = layout_of("t1");
    save_layout(&h.machine_store(), "flow:plans/a.flow", &layout).unwrap();
    assert_eq!(choose(Some("plans/a.flow")).source, DeliverySourceChoice::plan());
    assert_eq!((h.read(FLOW), h.read("plans/a.flow")), (flow_body(), flow_body()));
    assert_eq!(plan_layout(&h), layout);
    // A choice with no import keeps the plan that is there.
    choose(None);
    assert_eq!(h.read(FLOW), flow_body());
}

/// DSR-FR-WTTJ, DSR-FR-AKUD: a plan of an older version is copied one time, and the
/// old file stays. A plan that exists wins. A file that is no plan changes nothing.
#[test]
fn the_plan_of_an_older_version_is_adopted_one_time() {
    // The text of the old file, the plan that is there, the plan that another computer
    // made of the old file, and the plan after the open.
    let valid = flow_body();
    let v = Some(valid.as_str());
    let bad = Some(r#"{ "version": 2 }"#);
    for (case, old_text, there, remote, after) in [
        ("copied", v, None, None, v),
        ("a plan wins", v, Some(""), None, Some("")),
        ("no file", None, None, None, None),
        ("not valid", bad, None, None, None),
        ("the other computer wins", v, None, Some(""), Some("")),
        ("the other plan is not valid", v, None, bad, v),
    ] {
        let h = Harness::new();
        h.app.manage(PlanWatcher::default());
        let told = listen(&h.handle(), crate::delivery::plan_file::DELIVERY_PLAN_MOVED);
        for (path, text) in [("plans/a.flow", old_text), (FLOW, there)] {
            if let Some(text) = text {
                h.write(path, text);
            }
        }
        let layout = layout_of("t1");
        save_layout(&h.machine_store(), "flow:plans/a.flow", &layout).unwrap();
        let journal = PublishJournal { fields: ["t1".to_string()].into(), ..Default::default() };
        write_publish_journal(&h.machine_store(), "plans/a.flow", &journal).unwrap();
        let old = DeliverySettings {
            source: DeliverySourceChoice::old("plans/a.flow"),
            ..Default::default()
        };
        h.save_delivery_settings(&old);
        for _ in 0..2 {
            let project = h.app.state::<crate::project::ProjectState>();
            crate::delivery::plan_file::on_store_settled(
                &h.handle(),
                &project,
                remote.map(str::to_string),
            );
        }

        let text = |path: &str| std::fs::read_to_string(h.dir.path().join(path)).ok();
        assert_eq!(text(FLOW).as_deref(), after, "{case}");
        assert_eq!(text("plans/a.flow").as_deref(), old_text, "{case}: the old file stays");
        let adopted = after.is_some();
        let source = if adopted { DeliverySourceChoice::plan() } else { old.source };
        assert_eq!(h.delivery_settings().source, source, "{case}");
        // A plan that was there did not move.
        let moved = adopted && there.is_none();
        assert_eq!(told.lock().unwrap().len(), usize::from(moved), "{case}");
        let watch = h.app.state::<PlanWatcher>();
        let notice =
            PlanMoved { from: "plans/a.flow".into(), differs: case == "the other computer wins" };
        assert_eq!(watch.take_notice(), moved.then_some(notice), "{case}");
        assert_eq!(watch.take_notice(), None, "{case}: one time");
        if case == "copied" {
            assert_eq!(plan_layout(&h), layout);
            let (app, buffer) = (h.handle(), &crate::logging::BUFFER);
            let taken = read_publish_journal(&app, buffer, &h.machine_store(), FLOW).unwrap();
            assert_eq!(taken, journal, "a retry of a publish makes nothing a second time");
        }
    }
}

/// DSR-FR-RQDU: a plan that could not be copied waits. A change of the Type mapping
/// stores the mapping and decides nothing about the plan.
#[test]
fn a_mapping_change_leaves_a_plan_that_waits() {
    let h = Harness::new();
    let app = h.handle();
    let old = DeliverySettings {
        source: DeliverySourceChoice::old("plans/a.flow"),
        ..Default::default()
    };
    h.save_delivery_settings(&old);
    // The file is there now, and the author did not ask for it.
    h.write("plans/a.flow", &flow_body());
    let mapped = DeliverySettings { untyped: Some(MappedKind::Task), ..old };
    assert_eq!(set_settings_impl(&app, mapped.clone()).unwrap(), mapped);
    assert_eq!(h.delivery_settings(), mapped);
    assert!(!h.dir.path().join(FLOW).exists());
    // The choice of a plan ends it.
    let chosen = DeliverySettings { source: DeliverySourceChoice::plan(), ..mapped };
    assert_eq!(set_settings_impl(&app, chosen.clone()).unwrap(), chosen);
    assert_eq!(h.read(FLOW), "");
}

/// DSR-FR-KKTH, PST-FR-BTJK, MBW-FR-QWNS: on a main branch that the author did not
/// confirm, the plan is written in the storage root, and no file of the project is
/// written. A stream does not take the plan.
#[test]
fn a_change_of_the_plan_needs_no_confirmation_of_the_main_branch() {
    let h = Harness::new();
    let app = h.handle();
    let repo = git2::Repository::open(h.dir.path()).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    let tree = repo.find_tree(repo.index().unwrap().write_tree().unwrap()).unwrap();
    let by = git2::Signature::now("Test", "test@example.com").unwrap();
    repo.commit(Some("HEAD"), &by, &by, "seed", &tree, &[]).unwrap();
    h.app.manage(crate::git::write_guard::commands::WriteGuardState::offline());
    h.app.manage(crate::global_settings::GlobalSettingsStore::in_memory());
    h.app.manage(crate::github_tokens::GithubTokens::default());
    let stored = mount_store(&h);
    let told = listen(&app, crate::watcher::ARTIFACT_CHANGED_EXTERNALLY);

    let other = crate::artifacts::save_artifact_contents_blocking(&app, "plans/a.flow", "");
    assert!(other.unwrap_err().starts_with(crate::git::ERR_MAIN_BRANCH_WRITE_UNCONFIRMED));
    crate::delivery::plan_file::save(&app, &flow_body()).unwrap();
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), flow_body());
    // PST-FR-JIVM: an open Map tab shows it.
    assert_eq!(told.lock().unwrap().len(), 1);
    save(&app, "", Some("no-such-stream"), None).unwrap();
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), "");
    assert!(!h.dir.path().join(FLOW).exists(), "nothing is in the project");
}

/// PST-FR-HQXB, FLO-FR-31: a save of the canvas keeps what somebody else changed in
/// the plan since the canvas read it. The author wins one field.
#[test]
fn a_save_of_the_canvas_joins_the_plan_on_the_disk() {
    let plan = |items: &[(&str, &str)]| {
        let items: Vec<_> = items
            .iter()
            .map(|(id, name)| json!({ "id": id, "kind": "task", "name": name }))
            .collect();
        json!({ "version": 3, "items": items, "edges": [] }).to_string()
    };
    let base = plan(&[("t1", "A")]);
    let child = json!({ "version": 3, "edges": [], "items": [
        { "id": "f1", "kind": "feature", "name": "F" },
        { "id": "t1", "kind": "task", "name": "Mine", "parentId": "f1" }
    ] })
    .to_string();
    let feature = json!({ "version": 3, "edges": [], "items": [
        { "id": "f1", "kind": "feature", "name": "F" }
    ] })
    .to_string();
    let (joined, replaced) = (Some(OthersChange::Joined), Some(OthersChange::Replaced));
    for (case, base, there, body, others, after) in [
        ("nobody", &base, base.clone(), plan(&[("t1", "Mine")]), None, vec!["Mine"]),
        (
            "another item",
            &base,
            plan(&[("t1", "A"), ("t2", "Yours")]),
            plan(&[("t1", "Mine")]),
            joined,
            vec!["Mine", "Yours"],
        ),
        (
            "one field",
            &base,
            plan(&[("t1", "Yours")]),
            plan(&[("t1", "Mine")]),
            joined,
            vec!["Mine"],
        ),
        (
            "a parent that goes",
            &feature,
            plan(&[("t2", "Yours")]),
            child,
            replaced,
            vec!["F", "Mine"],
        ),
    ] {
        let h = Harness::new();
        h.write(FLOW, &there);
        let saved = save(&h.handle(), &body, None, Some(base)).unwrap();
        assert_eq!(saved.others, others, "{case}");
        let text = h.read(FLOW);
        assert_eq!(saved.checksum, crate::fs::sha256_bytes(text.as_bytes()), "{case}");
        let names: Vec<_> =
            parse_valid(&text).unwrap().items.iter().map(|i| i.name.clone()).collect();
        assert_eq!(names, after, "{case}");
    }
}

/// PST-FR-JIVM: the watch sees a plan that somebody else wrote in the storage root, and
/// tells its text.
#[test]
fn the_watch_tells_a_plan_that_somebody_else_wrote() {
    let h = Harness::new();
    h.app.manage(PlanWatcher::default());
    let stored = mount_store(&h);
    let told = listen(&h.handle(), crate::watcher::ARTIFACT_CHANGED_EXTERNALLY);
    let root = h.app.state::<crate::project::ProjectState>().require_root().unwrap();
    crate::delivery::plan_watch::start(&h.handle(), &root);

    std::fs::write(&stored, flow_body()).unwrap();

    let checksum = crate::fs::sha256_bytes(flow_body().as_bytes());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !told.lock().unwrap().iter().any(|event| event.contains(&checksum)) {
        assert!(std::time::Instant::now() < deadline, "the watch told nothing");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.app.state::<PlanWatcher>().stop();
}
