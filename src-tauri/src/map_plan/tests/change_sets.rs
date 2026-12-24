//! MPR-FR-GVOD to MPR-FR-YQBK: the rows that rework the change requests of a
//! feature that have no task yet, and their order.

use super::*;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::model::UnpublishedView;
use crate::factory::orchestrator::ops_control::get_state_impl;
use crate::factory::orchestrator::ops_publish::record_unpublished_change_request;
use crate::logging::BUFFER;

fn feature() -> ChangeItem {
    ChangeItem { id: "issue-2".into(), name: "Feature".into(), kind: Some("feature".into()) }
}

/// An unpublished change request of the feature `issue-2`.
fn change_request(plan: &Plan, name: &str, prompt: &str) -> String {
    let root = plan.h.root();
    let made = crate::drafts::create_draft_impl(&root, Some(name), None).unwrap();
    crate::drafts::save_draft_file_impl(&root, &made.draft.id, &made.file, prompt).unwrap();
    let id = made.draft.id;
    record_unpublished_change_request(&plan.app(), &BUFFER, &LiveEffects, "issue-2", &id).unwrap();
    id
}

fn unpublished(plan: &Plan) -> Vec<UnpublishedView> {
    get_state_impl(&plan.app(), &BUFFER, &LiveEffects).unwrap().unpublished
}

fn from_to(field: &str, before: Value, after: Value) -> RowChange {
    RowChange { before, ..change(field, after) }
}

fn modify(key: &str, draft_id: &str, changes: Vec<RowChange>) -> MapPlanRow {
    let fields = ModifyDraftFields {
        draft_id: draft_id.into(),
        name: "Change".into(),
        item: feature(),
        changes,
    };
    row(key, RowFields::ModifyDraft(fields))
}

fn drop_row(key: &str, draft_id: &str) -> MapPlanRow {
    let fields =
        DropDraftFields { draft_id: draft_id.into(), name: "Change".into(), item: feature() };
    row(key, RowFields::DropDraft(fields))
}

fn new_row(key: &str, after: Vec<OrderRef>) -> MapPlanRow {
    let mut row = draft_row(key, key, "Text.\n");
    let RowFields::NewDraft(fields) = &mut row.fields else { unreachable!() };
    fields.item = Some(feature());
    fields.after = after;
    row
}

/// MPR-FR-NVRH, MPR-FR-GVOD, MPR-FR-YQBK, MPR-FR-VMXC, DHS-FR-FMUR,
/// DHS-FR-08: accepting the row writes the name, the prompt, and the order. The
/// prompt before it is the `Original`, and the new one is a version with no
/// hunk. No request goes to GitHub. A second accepted text settles no second
/// `Original`, and a text that the prompt holds already settles nothing.
#[test]
fn accepting_a_changed_change_request_writes_it() {
    let plan = setup();
    let a = change_request(&plan, "A", "Old.\n");
    let b = change_request(&plan, "B", "Other.\n");
    let after = json!([{ "draft": b, "name": "B" }, { "item": "issue-3", "name": "Task" }]);
    let changes = vec![
        from_to("name", json!("A"), json!("A with S3")),
        from_to("body", json!("Old.\n"), json!("New.\n")),
        from_to("after", json!([]), after),
    ];
    let proposal = record(&plan, vec![modify("m", &a, changes)]);
    plan.h.fake.lock().calls.clear();
    let shares = crate::synthesis_store::tests::ShareLog::install(&plan.app());
    let decided = accept(&plan, &proposal, "m").unwrap();
    assert_eq!(row_of(&decided, "m").state, RowState::Accepted, "{:?}", row_of(&decided, "m"));
    assert!(plan.h.fake.calls().is_empty());
    assert!(shares.take().contains(&a), "SBY-FR-XOMT: an accepted change is shared");
    let root = plan.h.root();
    let now = crate::drafts::read_draft_prompt(&root, &a).unwrap();
    assert_eq!((now.draft.name.as_str(), now.content.as_str()), ("A with S3", "New.\n"));
    assert_eq!(unpublished(&plan)[0].after, [b, "issue-3".to_string()]);
    let versions = || {
        let list = crate::draft_history::list_impl(&root, &a).unwrap();
        let mut entries = list.entries;
        entries.sort_by_key(|e| e.seq);
        entries.iter().map(|e| serde_json::to_value(&e.source).unwrap()).collect::<Vec<Value>>()
    };
    assert_eq!(versions().len(), 2, "the Original and the accepted text");
    assert_eq!(versions()[0]["kind"], json!("original"));
    assert_eq!(versions()[1]["proposalId"], json!(proposal.id));
    assert_eq!(versions()[1]["hunkId"], Value::Null);
    for (after, count) in [("Newer.\n", 3), ("Newer.\n", 3)] {
        let changes = vec![from_to("body", json!("New.\n"), json!(after))];
        let next = record(&plan, vec![modify("m", &a, changes)]);
        let decided = accept(&plan, &next, "m").unwrap();
        assert_eq!(row_of(&decided, "m").state, RowState::Accepted);
        assert_eq!(versions().len(), count);
        assert_eq!(versions().iter().filter(|v| v["kind"] == json!("original")).count(), 1);
    }
}

/// MPR-FR-NVRH: a name or a prompt that is not the one of the proposal fails
/// the row, and nothing is written.
#[test]
fn a_change_request_that_was_edited_is_not_overwritten() {
    for (field, before) in [("name", "Before"), ("body", "Before.\n")] {
        let plan = setup();
        let a = change_request(&plan, "A", "Edited by the author.\n");
        let changes = vec![from_to(field, json!(before), json!("After"))];
        let proposal = record(&plan, vec![modify("m", &a, changes)]);
        let row = row_of(&accept(&plan, &proposal, "m").unwrap(), "m").clone();
        let error = row.error.unwrap();
        assert_eq!((row.state, error.code.as_str()), (RowState::Failed, "changed_on_tracker"));
        assert_eq!(error.conflict.unwrap().field, field);
        let now = crate::drafts::read_draft_prompt(&plan.h.root(), &a).unwrap();
        assert_eq!(now.content, "Edited by the author.\n");
        assert_eq!(now.draft.name, "A");
    }
}

/// MPR-FR-FTNW, MPR-FR-INZT: a drop archives the draft, so the feature loses the
/// change request. A second row for the same draft finds it gone.
#[test]
fn a_drop_archives_the_change_request() {
    let plan = setup();
    let a = change_request(&plan, "A", "Text.\n");
    let proposal = record(&plan, vec![drop_row("d", &a), drop_row("again", &a)]);
    let decided = accept(&plan, &proposal, "d").unwrap();
    assert_eq!(row_of(&decided, "d").state, RowState::Accepted);
    let status = crate::drafts::draft_record(&plan.h.root(), &a).unwrap().status;
    assert_eq!(status, crate::drafts::DraftStatus::Archived);
    assert!(unpublished(&plan).is_empty());
    let gone = row_of(&accept(&plan, &proposal, "again").unwrap(), "again").clone();
    let error = gone.error.unwrap();
    assert_eq!((error.code.as_str(), error.retryable), ("change_unavailable", false));
}

/// MPR-FR-INZT: a change request that has a task or an issue, and one that a run
/// holds, take no rework, and nothing is written.
#[test]
fn a_change_request_with_a_task_or_a_run_takes_no_rework() {
    use crate::factory::orchestrator::store::{home, update};
    for held_by in ["task", "issue", "run"] {
        let plan = setup();
        let a = change_request(&plan, "A", "Text.\n");
        let home = home(&plan.app()).unwrap();
        if held_by != "run" {
            update(&home, |state| {
                let record = &mut state.unpublished[0];
                match held_by {
                    "task" => record.item_id = Some("issue-3".into()),
                    _ => record.issue = Some(Default::default()),
                }
                Ok(())
            })
            .unwrap();
        } else {
            let mut run =
                crate::graduation::GraduationRun::new_for_test("g1", &a, "2026-12-01T09:00:00Z");
            run.project_key = home.project_key.clone();
            crate::graduation::save_run(&plan.app(), &mut run).unwrap();
        }
        let changes = vec![from_to("body", json!("Text.\n"), json!("New.\n"))];
        let proposal = record(&plan, vec![modify("m", &a, changes), drop_row("d", &a)]);
        for key in ["m", "d"] {
            let row = row_of(&accept(&plan, &proposal, key).unwrap(), key).clone();
            assert_eq!(row.error.unwrap().code, "change_unavailable", "{held_by} {key}");
        }
        let now = crate::drafts::read_draft_prompt(&plan.h.root(), &a).unwrap();
        assert_eq!(now.content, "Text.\n", "{held_by}");
        assert_eq!(now.draft.status, crate::drafts::DraftStatus::Active, "{held_by}");
    }
}

/// MPR-FR-GVOD, MPR-FR-EDTS: the author does not edit a rework before the accept.
#[test]
fn a_rework_takes_no_edit() {
    let plan = setup();
    let a = change_request(&plan, "A", "Text.\n");
    let changes = vec![from_to("name", json!("A"), json!("B"))];
    let proposal = record(&plan, vec![modify("m", &a, changes), drop_row("d", &a)]);
    let edits: crate::map_plan::RowEdits = serde_json::from_value(json!({ "name": "C" })).unwrap();
    for key in ["m", "d"] {
        let refused = crate::map_plan::accept_row_with_edits(
            &plan.app(),
            &plan.discussion,
            &proposal.id,
            key,
            Some(&edits),
        );
        assert_eq!(refused.unwrap_err().code, "field_invalid", "{key}");
    }
}

/// MPR-FR-YQBK: the order between two rows is stored when both are accepted, in
/// either sequence. A rejected row gives no order and blocks nothing.
#[test]
fn the_order_of_two_rows_waits_for_both() {
    for first in ["a", "b"] {
        let plan = setup();
        let rows =
            vec![new_row("a", vec![]), new_row("b", vec![OrderRef::Row { row: "a".into() }])];
        let proposal = record(&plan, rows);
        accept(&plan, &proposal, first).unwrap();
        assert!(unpublished(&plan).iter().all(|u| u.after.is_empty()), "{first} alone");
        let decided = accept(&plan, &proposal, if first == "a" { "b" } else { "a" }).unwrap();
        let id = |key: &str| row_of(&decided, key).result.clone().unwrap().draft_id.unwrap();
        let of_b = unpublished(&plan).into_iter().find(|u| u.draft_id == id("b")).unwrap();
        assert_eq!(of_b.after, [id("a")], "{first} first");
    }
    let plan = setup();
    let rows = vec![new_row("a", vec![]), new_row("b", vec![OrderRef::Row { row: "a".into() }])];
    let proposal = record(&plan, rows);
    reject(&plan, &proposal, "a").unwrap();
    let decided = accept(&plan, &proposal, "b").unwrap();
    assert_eq!(row_of(&decided, "b").state, RowState::Accepted);
    assert!(unpublished(&plan)[0].after.is_empty());
}

/// MPR-FR-HXPF: the follow-up names each reworked change by its id and says
/// what became of it.
#[test]
fn the_follow_up_names_the_reworked_changes() {
    let mut rows = vec![modify("m", "d-1", Vec::new()), drop_row("x", "d-2")];
    for row in &mut rows {
        row.state = RowState::Accepted;
        row.result = Some(RowResult::default());
    }
    let plan = setup();
    let mut proposal = record(&plan, vec![draft_row("a", "A", "x")]);
    proposal.rows = rows;
    let text = crate::map_plan::follow_up::follow_up_body(&proposal, "planner");
    assert!(text.contains("the change d-1 \"Change\", which was updated"), "{text}");
    assert!(text.contains("the change d-2 \"Change\", which was archived"), "{text}");
}
