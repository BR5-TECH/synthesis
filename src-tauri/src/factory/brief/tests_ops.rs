//! The operations of the brief on an open project (`FBR-factory-brief.md`), in
//! a mock application with a real repository.

use super::journal;
use super::ops::*;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::orchestrator::model::{ItemStatus, ProposalDecision};
use crate::factory::orchestrator::recompute::recompute_impl;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::store::{home, load, update};
use crate::factory::orchestrator::tests_fake::{flow_harness, plan_body, FakeEffects, FLOW};
use crate::factory::settings::read_record;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::{
    save_factory_settings_to, Focus, ShelfEntry, ShelfTarget,
};

/// Commit the whole working copy on `main` at a given time.
fn commit(h: &Harness, message: &str, seconds: i64) -> String {
    let repo = git2::Repository::open(h.dir.path()).unwrap();
    let mut index = repo.index().unwrap();
    index.add_all(["*"], git2::IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let who = git2::Signature::new("A", "a@example.com", &git2::Time::new(seconds, 0)).unwrap();
    let parent = repo.find_reference("refs/heads/main").ok().map(|r| r.peel_to_commit().unwrap());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repo.commit(Some("refs/heads/main"), &who, &who, message, &tree, &parents).unwrap().to_string()
}

/// FBR-FR-CJCH, FBR-FR-NHUT, FBR-FR-DFFE, FOR-FR-FHCP: the first pass sets the
/// base, a later pass writes what changed one time, and a line that cannot be
/// read is skipped.
#[test]
fn a_pass_writes_each_change_of_status_one_time() {
    let h = flow_harness();
    let app = h.handle();
    let fx = FakeEffects::default();
    let home = home(&app).unwrap();
    recompute_impl(&app, &BUFFER, &fx);
    assert!(journal::read(&home).unwrap().is_empty(), "the first pass has nothing to compare");

    let mut body = plan_body();
    body["items"].as_array_mut().unwrap().push(serde_json::json!(
        { "id": "d2", "kind": "defect", "name": "D2" }
    ));
    h.write(FLOW, &body.to_string());
    recompute_impl(&app, &BUFFER, &fx);
    recompute_impl(&app, &BUFFER, &fx);
    let records = journal::read(&home).unwrap();
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!((records[0].item_id.as_str(), records[0].before), ("d2", None));
    assert_eq!(records[0].after, ItemStatus::NotApproved);

    home.dir.append_lines(home.journal_path(), &["not json".to_string()]).unwrap();
    assert_eq!(journal::read(&home).unwrap().len(), 1);
    let brief = get_brief_impl(&app, &BUFFER, &fx, None).unwrap();
    assert_eq!(brief.changed.unwrap()[0].item_id, "d2");
}

/// FBR-FR-ESSI, FBR-FR-AOZH: a visit moves forward only, and a brief counts
/// from it unless the call names another instant.
#[test]
fn a_visit_moves_forward_only() {
    let h = flow_harness();
    let app = h.handle();
    let fx = FakeEffects::default();
    let since = |arg: Option<&str>| get_brief_impl(&app, &BUFFER, &fx, arg).unwrap().since;
    assert!(since(None) < crate::notes::now_rfc3339(), "a first brief looks back");
    mark_seen_impl(&app, &BUFFER, "2026-05-02T00:00:00Z").unwrap();
    mark_seen_impl(&app, &BUFFER, "2026-05-01T00:00:00Z").unwrap();
    assert_eq!(since(None), "2026-05-02T00:00:00Z");
    assert_eq!(since(Some("2026-01-01")), "2026-01-01");
}

/// FBR-FR-RGAH, FBR-FR-GZBG: a commit of the default branch that no task made
/// shows with the HLD features of the specifications that it changed. The pull
/// request of a task, and a commit before the last visit, do not.
#[test]
fn work_outside_the_factory_shows_with_its_hld_features() {
    let h = flow_harness();
    let app = h.handle();
    let fx = FakeEffects::default();
    let day = 86_400;
    h.write("src/a.rs", "a");
    commit(&h, "Before the visit (#1)", day);
    h.write("specifications/core/ABC-x.md", "# X\n\n**HLD:** A-1, A-2\n\n## Intent\n");
    let outside = commit(&h, "Add X (#2)", 3 * day);
    h.write("src/a.rs", "b");
    commit(&h, "Factory work (#3)", 4 * day);
    update(&home(&app).unwrap(), |state| {
        state.task_mut("t1").pull_request = Some(crate::graduation::RunPullRequest {
            number: 3,
            url: "https://github.com/acme/widgets/pull/3".into(),
            state: crate::graduation::PullRequestState::Merged,
            head: "task/t1".into(),
            base: "main".into(),
            created_at: String::new(),
            state_checked_at: String::new(),
        });
        Ok(())
    })
    .unwrap();

    let brief = get_brief_impl(&app, &BUFFER, &fx, Some("1970-01-03T00:00:00Z")).unwrap();
    let merges = brief.outside.unwrap();
    assert_eq!(merges.len(), 1, "{merges:?}");
    assert_eq!((merges[0].title.as_str(), merges[0].pull_request), ("Add X (#2)", Some(2)));
    assert_eq!(merges[0].commit, outside[..7]);
    assert_eq!(merges[0].feature_ids, ["A-1", "A-2"]);
}

/// FBR-FR-UENR: a part that has no source is `null`, and the others answer.
#[test]
fn a_part_that_cannot_be_read_leaves_the_others() {
    let h = flow_harness();
    let app = h.handle();
    let home = home(&app).unwrap();
    home.dir.write_bytes_atomic(home.journal_path(), &[0xff, 0xfe, 0x00]).unwrap();
    let brief = get_brief_impl(&app, &BUFFER, &FakeEffects::default(), None).unwrap();
    assert!(brief.changed.is_none(), "the journal is not text");
    assert!(brief.outside.is_none(), "the repository has no default branch");
    assert!(brief.reminders.is_some());
    assert_eq!(brief.setup.len(), 4, "each role slot is unset");
}

/// FBR-FR-HWAJ, HLI-FR-AZCB: the gaps of the HLD are counts of the brief. A
/// specification closes a gap, and a feature on the shelf is not one. An HLD
/// file that does not read leaves the part out.
#[test]
fn the_gaps_of_the_hld_are_reminders() {
    let h = flow_harness();
    let app = h.handle();
    h.write("docs/HLD.md", "- **A-1 Cited.** x\n- **A-8 Shelf.** z\n- **A-9 Free.** y\n");
    h.write("specifications/core/A-a.md", "# Alpha\n**HLD:** A-1\n");
    h.write("specifications/core/B-b.md", "# Beta\n");
    let mut record = read_record(&h.root()).unwrap();
    record.shelf = vec![ShelfEntry {
        target: ShelfTarget::HldFeature { feature_id: "A-8".into() },
        note: None,
        until: None,
        at: "2026-01-01T00:00:00Z".into(),
    }];
    save_factory_settings_to(&h.root(), &record).unwrap();
    let counts = || {
        let brief = get_brief_impl(&app, &BUFFER, &FakeEffects::default(), None).unwrap();
        brief.reminders.map(|r| (r.unplanned, r.off_hld_specifications))
    };
    assert_eq!(counts(), Some((1, 1)));
    h.write("specifications/core/B-b.md", "# Beta\n**HLD:** A-9\n");
    assert_eq!(counts(), Some((0, 0)));
    h.root().write_bytes_atomic("docs/HLD.md", &[0xff, 0xfe, 0x41]).unwrap();
    assert_eq!(counts(), None);
}

/// FBR-FR-MWKJ: a feature whose tasks are all delivered is a reminder until its ticket
/// is closed, and the text of the brief says so.
#[test]
fn a_delivered_feature_with_an_open_ticket_is_a_reminder() {
    use crate::factory::orchestrator::ops_items::approve_impl;
    let (h, fx) = (Harness::github_plan(), FakeEffects::default());
    let app = h.handle();
    let close = |number: u64| {
        let mut fake = h.fake.lock();
        fake.issues.iter_mut().find(|i| i.number == number).unwrap().state = "closed".into();
    };
    let to_close = || {
        crate::delivery::github::load_plan_impl(&app, true).unwrap();
        let brief = get_brief_impl(&app, &BUFFER, &fx, None).unwrap();
        let text = crate::factory::brief::text::brief_text(&brief, &|id| id.to_string());
        let ids = brief.reminders.unwrap().features_to_close;
        assert_eq!(text.contains("its ticket is still open"), !ids.is_empty(), "{text}");
        ids
    };
    assert!(to_close().is_empty(), "the task #3 is open");
    let revision = Snapshot::take(&app, &fx).unwrap().plan.revision;
    approve_impl(&app, &BUFFER, &fx, "issue-2", &revision).unwrap();
    close(3);
    assert_eq!(to_close(), ["issue-2"]);
    close(2);
    assert!(to_close().is_empty());
}

/// FBR-FR-HWAJ, FOR-FR-RFUY: a shelf entry is a reminder from its date on.
#[test]
fn a_shelf_entry_comes_back_on_its_date() {
    let h = flow_harness();
    let app = h.handle();
    let entry = |id: &str, until: Option<&str>| ShelfEntry {
        target: ShelfTarget::Item { item_id: id.into() },
        note: None,
        until: until.map(str::to_string),
        at: "2026-01-01T00:00:00Z".into(),
    };
    let mut record = read_record(&h.root()).unwrap();
    record.shelf =
        vec![entry("t1", Some("2020-01-01")), entry("t2", Some("9999-01-01")), entry("d1", None)];
    save_factory_settings_to(&h.root(), &record).unwrap();
    let brief = get_brief_impl(&app, &BUFFER, &FakeEffects::default(), None).unwrap();
    let due = brief.reminders.unwrap().shelf_due;
    assert_eq!(due.iter().map(|e| e.target.id()).collect::<Vec<_>>(), ["t1"]);
}

/// FBR-FR-BJEJ, FBR-FR-LIII: the author sets and removes the focus. A newer
/// proposal replaces an older one, an accept stores its text, and a reject
/// stores nothing. Each decision removes the proposal.
#[test]
fn the_author_decides_the_focus() {
    let h = flow_harness();
    let app = h.handle();
    let fx = FakeEffects::default();
    let focus = |text: &str| Focus { text: text.into(), item_ids: vec!["f1".into()] };
    let set = |f| set_focus_impl(&app, &BUFFER, &fx, f);
    let text = |b: super::model::FactoryBrief| b.focus.map(|f| f.text);
    assert_eq!(text(set(Some(focus(" Ship it "))).unwrap()).as_deref(), Some("Ship it"));
    let long = set(Some(focus(&"x".repeat(501)))).unwrap_err();
    assert_eq!(long.code, "focus_too_long");

    let propose = |t: &str| record_focus_proposal(&app, &BUFFER, focus(t), "agent", "c1").unwrap();
    let old = propose("Old");
    let new = propose("New");
    let decide = |id: &str, d| decide_focus_impl(&app, &BUFFER, &fx, id, d);
    let gone = decide(&old, ProposalDecision::Accept).unwrap_err();
    assert_eq!(gone.code, "unknown_proposal");
    assert_eq!(text(decide(&new, ProposalDecision::Accept).unwrap()).as_deref(), Some("New"));
    let third = propose("Third");
    let brief = decide(&third, ProposalDecision::Reject).unwrap();
    assert!(brief.focus_proposal.is_none());
    assert_eq!(text(brief).as_deref(), Some("New"), "a reject stores nothing");
    assert!(load(&home(&app).unwrap()).unwrap().focus_proposal.is_none());
    assert_eq!(text(set(None).unwrap()), None);
}

/// FBR-FR-NDQR: with no project open, each operation refuses.
#[test]
fn each_operation_needs_an_open_project() {
    let h = flow_harness();
    let app = h.handle();
    let fx = FakeEffects::default();
    h.close();
    let codes = [
        get_brief_impl(&app, &BUFFER, &fx, None).unwrap_err().code,
        mark_seen_impl(&app, &BUFFER, "2026-05-02T00:00:00Z").unwrap_err().code,
        set_focus_impl(&app, &BUFFER, &fx, None).unwrap_err().code,
        decide_focus_impl(&app, &BUFFER, &fx, "x", ProposalDecision::Reject).unwrap_err().code,
    ];
    assert_eq!(codes, ["no_project_open"; 4]);
}

/// FBR-FR-JLVL: a brief logs the counts of its parts, and neither the text of
/// the focus nor the name of an item.
#[test]
fn a_brief_logs_counts_and_no_text() {
    use crate::logging::{LogBuffer, LogFilter, LogLevel};
    static LOG: LogBuffer = LogBuffer::new();
    let h = Harness::with_buffer(&LOG);
    h.write(FLOW, &plan_body().to_string());
    h.save_delivery_settings(&crate::delivery::settings::DeliverySettings {
        source: crate::delivery::settings::DeliverySourceChoice::plan(),
        ..Default::default()
    });
    let (app, fx) = (h.handle(), FakeEffects::default());
    let focus = Focus { text: "A private goal".into(), item_ids: vec!["f1".into()] };
    set_focus_impl(&app, &LOG, &fx, Some(focus)).unwrap();
    get_brief_impl(&app, &LOG, &fx, None).unwrap();
    let all = LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() };
    let text = serde_json::to_string(&LOG.query(&all, None, 1000).unwrap().records).unwrap();
    assert!(text.contains("get_factory_brief") && text.contains("\"stuck\":0"), "{text}");
    assert!(!text.contains("A private goal") && !text.contains("Secret feature"), "{text}");
}

/// FBR-FR-DFFE: a journal over its limit keeps the newest records.
#[test]
fn the_journal_keeps_the_newest_records() {
    let h = flow_harness();
    let home = home(&h.handle()).unwrap();
    let line = |i: usize| format!(r#"{{"at":"{i:06}","itemId":"t1","after":"ready"}}"#);
    let lines: Vec<String> = (0..journal::MAX_RECORDS + 2).map(line).collect();
    home.dir.write_text_atomic(home.journal_path(), &format!("{}\n", lines.join("\n"))).unwrap();
    journal::trim(&home).unwrap();
    let kept = journal::read(&home).unwrap();
    assert_eq!((kept.len(), kept[0].at.as_str()), (journal::MAX_RECORDS, "000002"));
    assert_eq!(kept.last().unwrap().at, format!("{:06}", journal::MAX_RECORDS + 1));
}
