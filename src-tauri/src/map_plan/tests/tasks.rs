//! MPR-FR-XPXP: a `new_draft` row.

use super::*;

/// MPR-FR-XPXP, MPR-FR-VMXC: accepting a `new_draft` row creates one task with
/// the name and the prompt of the row, holds its id, and makes no request to
/// GitHub. It needs no GitHub source.
#[test]
fn accepting_a_task_row_creates_the_task() {
    let plan = setup();
    plan.h.select_project(None);
    plan.h.save_delivery_settings(&crate::delivery::settings::DeliverySettings::default());
    let proposal = record(&plan, vec![task_row("a", "Finish the thing", "Write the prompt.\n")]);
    let shares = crate::synthesis_store::tests::ShareLog::install(&plan.app());
    let decided = accept(&plan, &proposal, "a").unwrap();
    let row = row_of(&decided, "a");
    assert_eq!(row.state, RowState::Accepted);
    let id = row.result.clone().unwrap().task_id.unwrap();
    // SBY-FR-XOMT: the accepted task is shared.
    assert_eq!(shares.take(), [id.as_str()]);
    let root = plan.h.root();
    let record = crate::tasks::task_record(&root, &id).unwrap();
    assert_eq!(record.name, "Finish the thing");
    let file = crate::tasks::prompt_file_name("Finish the thing");
    let contents = crate::tasks::load_task_file_impl(&root, &id, &file).unwrap();
    assert_eq!(contents.body, "Write the prompt.\n");
    assert!(plan.h.fake.calls().is_empty(), "a task row makes no request");
    assert_eq!(listed(&plan)[0], decided);
}

/// MPR-FR-XPXP: two task rows make two tasks, each its own.
#[test]
fn each_task_row_makes_one_task() {
    let plan = setup();
    let proposal = record(&plan, vec![task_row("a", "One", "x"), task_row("b", "Two", "y")]);
    let one = accept(&plan, &proposal, "a").unwrap();
    let two = accept(&plan, &proposal, "b").unwrap();
    let id =
        |p: &MapPlanProposal, key: &str| row_of(p, key).result.clone().unwrap().task_id.unwrap();
    assert_ne!(id(&one, "a"), id(&two, "b"));
}

/// A discussion of the Factory surface `surface` with the subject `issue-2`.
fn factory_discussion(
    plan: &Plan,
    surface: crate::comments::FactorySurface,
) -> crate::agent_conversations::ConversationOrigin {
    let subject = (!surface.has_no_subject()).then(|| "issue-2".to_string());
    let target = crate::comments::DiscussionTarget::Factory { surface, subject };
    let thread = crate::comments::open_discussion_unchecked(
        &plan.store(),
        &target,
        None,
        "@planner write a task".into(),
        Vec::new(),
        &human(),
        AT,
    )
    .unwrap();
    crate::agent_conversations::ConversationOrigin::of(&thread)
}

/// The unpublished tasks that the Factory state holds.
fn recorded(plan: &Plan) -> Vec<(String, String)> {
    use crate::factory::orchestrator::store::{home, load};
    load(&home(&plan.app()).unwrap())
        .unwrap()
        .unpublished
        .into_iter()
        .map(|u| (u.feature_id, u.task_id))
        .collect()
}

/// MPR-FR-HNNV: a `new_draft` row with no item, of a discussion of the Factory surface
/// `feature` or `change_request` records its task as an unpublished task
/// of the subject. A row of a Map thread and of the `floor` surface
/// records nothing.
#[test]
fn a_task_row_of_a_feature_discussion_belongs_to_the_feature() {
    use crate::comments::FactorySurface;
    let plan = setup();
    let mut expected = Vec::new();
    for surface in [FactorySurface::Feature, FactorySurface::FeatureTasks] {
        let origin = factory_discussion(&plan, surface);
        let rows = vec![task_row("task_text", "Coverage", "What the system must do.\n")];
        let proposal = record_map_plan_proposal(&plan.app(), &origin, rows, comment()).unwrap();
        let decided =
            accept_row(&plan.app(), origin.discussion_id(), &proposal.id, "task_text").unwrap();
        let id = row_of(&decided, "task_text").result.clone().unwrap().task_id.unwrap();
        expected.push(("issue-2".to_string(), id));
        assert_eq!(recorded(&plan), expected, "{surface:?}");
    }
    let origin = factory_discussion(&plan, FactorySurface::Floor);
    let proposal =
        record_map_plan_proposal(&plan.app(), &origin, vec![task_row("f", "F", "x")], comment())
            .unwrap();
    accept_row(&plan.app(), origin.discussion_id(), &proposal.id, "f").unwrap();
    let map = record(&plan, vec![task_row("m", "M", "y")]);
    accept(&plan, &map, "m").unwrap();
    assert_eq!(recorded(&plan), expected, "the floor and a Map thread record nothing");
}

/// MPR-FR-HNNV, MPR-FR-FKSW, FOR-FR-IHWP: the item of the row decides, and not
/// the subject `issue-2` of the discussion: a feature records the task, and a task takes it as its
/// task. A task that has one keeps it, and the accept and the task
/// stay.
#[test]
fn a_task_row_belongs_to_the_item_that_it_names() {
    use crate::comments::FactorySurface;
    let plan = setup();
    let origin = factory_discussion(&plan, FactorySurface::Feature);
    let named = |key: &str, id: &str| {
        let mut row = task_row(key, key, "What the system must do.\n");
        let RowFields::NewTask(fields) = &mut row.fields else { unreachable!() };
        fields.item = Some(TaskItem { id: id.into(), name: "Item".into(), kind: None });
        row
    };
    let rows = vec![named("a", "issue-2"), named("b", "issue-3"), named("c", "issue-3")];
    let proposal = record_map_plan_proposal(&plan.app(), &origin, rows, comment()).unwrap();
    let accepted = |key: &str| {
        let decided = accept_row(&plan.app(), origin.discussion_id(), &proposal.id, key).unwrap();
        let row = row_of(&decided, key);
        assert_eq!(row.state, RowState::Accepted, "{key}");
        row.result.clone().unwrap().task_id.unwrap()
    };
    let linked = || {
        let state = crate::factory::orchestrator::ops_control::get_state_impl(
            &plan.app(),
            &crate::logging::BUFFER,
            &crate::factory::orchestrator::effects::LiveEffects,
        )
        .unwrap();
        let plan_item = state.items.into_iter().find(|i| i.item_id == "issue-3").unwrap();
        serde_json::to_value(plan_item.task_text).unwrap()
    };
    let of_feature = accepted("a");
    assert_eq!(recorded(&plan), [("issue-2".to_string(), of_feature)]);
    let of_task = accepted("b");
    let link = linked();
    assert!(link.to_string().contains(&of_task), "{link}");
    let extra = accepted("c");
    assert_eq!(linked(), link, "the task keeps its task");
    assert!(crate::tasks::task_record(&plan.h.root(), &extra).is_ok());
    assert_eq!(recorded(&plan).len(), 1);
    for (id, code) in
        [("issue-3", "not_approvable"), ("issue-1", "not_approvable"), ("issue-99", "unknown_item")]
    {
        let refused = crate::factory::orchestrator::ops_publish::attach_task(
            &plan.app(),
            &crate::logging::BUFFER,
            &crate::factory::orchestrator::effects::LiveEffects,
            id,
            &extra,
        );
        assert_eq!(refused.unwrap_err().code, code, "{id}");
    }
}

/// MPR-FR-SDHR, MPR-FR-OUMM, MPR-FR-YQBK: the tasks of a package wait for
/// their feature row. When it is accepted, each one becomes a task of
/// the new feature, with its order. The subject of the discussion does not take
/// them.
#[test]
fn the_changes_of_a_package_belong_to_the_new_feature() {
    use crate::comments::FactorySurface;
    let plan = setup();
    let origin = factory_discussion(&plan, FactorySurface::Feature);
    let change = |key: &str, after: &[&str]| {
        let mut row = task_row(key, key, "What the system must do.\n");
        let RowFields::NewTask(fields) = &mut row.fields else { unreachable!() };
        fields.parent_row = Some("f".into());
        fields.after = after.iter().map(|k| OrderRef::Row { row: k.to_string() }).collect();
        row
    };
    let feature = create_row(
        "f",
        CreateIssueFields {
            title: "New feature".into(),
            body: None,
            issue_type: Some("Feature".into()),
            milestone: None,
            milestone_row: None,
            parent: None,
            labels: Vec::new(),
            release: None,
            priority: None,
            hld: None,
            ticket: None,
        },
    );
    let rows = vec![feature, change("a", &[]), change("b", &["a"])];
    let proposal = record_map_plan_proposal(&plan.app(), &origin, rows, comment()).unwrap();
    let accept = |key: &str| accept_row(&plan.app(), origin.discussion_id(), &proposal.id, key);
    assert_eq!(accept("a").unwrap_err().code, "parent_not_accepted");

    let made = accept("f").unwrap();
    let number = row_of(&made, "f").result.clone().unwrap().issue_number.unwrap();
    let id = format!("issue-{}", number.as_u64().unwrap());
    let task = |key: &str| {
        let decided = accept(key).unwrap();
        row_of(&decided, key).result.clone().unwrap().task_id.unwrap()
    };
    let (a, b) = (task("a"), task("b"));
    assert_eq!(recorded(&plan), [(id.clone(), a.clone()), (id, b.clone())]);
    use crate::factory::orchestrator::store::{home, load};
    let state = load(&home(&plan.app()).unwrap()).unwrap();
    let order = state.unpublished.into_iter().find(|u| u.task_id == b).unwrap().after;
    assert_eq!(order, [a]);
}
