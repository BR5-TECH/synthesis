//! The proof that the stored names of `PVC-product-vocabulary.md` PVC-FR-ODXM
//! stay. The code calls the object a task, and the records on disk keep the
//! names that each build of the application wrote.
//!
//! `fixtures/records.json` holds one record of each stored kind as it is on
//! disk. A test that writes its own record would follow a rename of a field,
//! and would then prove nothing. So change that file only together with a
//! migration of the stored data.

use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;

/// Assert that each value of `stored` is in `written` at the same place.
fn assert_kept(name: &str, stored: &Value, written: &Value) {
    match (stored, written) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in a {
                let found =
                    b.get(key).unwrap_or_else(|| panic!("{name}: `{key}` is gone: {written}"));
                assert_kept(name, value, found);
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{name}: {written}");
            a.iter().zip(b).for_each(|(a, b)| assert_kept(name, a, b));
        }
        _ => assert_eq!(stored, written, "{name}"),
    }
}

fn kept<T: Serialize + DeserializeOwned>(all: &Value, name: &str) {
    let stored = &all[name];
    assert!(!stored.is_null(), "no record {name}");
    let read: T = serde_json::from_value(stored.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_kept(name, stored, &serde_json::to_value(&read).unwrap());
}

// PVC-FR-ODXM: a record that an older build stored is read, and is written
// again with the same names.
#[test]
fn each_stored_record_is_read_and_written_with_its_stored_names() {
    let all: Value = serde_json::from_str(include_str!("fixtures/records.json")).unwrap();
    for name in ["comment_opened", "comment_added", "selection"] {
        kept::<crate::comments::Event>(&all, name);
    }
    kept::<crate::comments::FactorySurface>(&all, "factory_surface");
    kept::<crate::tasks::TaskRecord>(&all, "task_record");
    kept::<crate::task_history::TaskHistoryEntry>(&all, "history_entry");
    kept::<crate::new_task_proposals::NewTaskProposal>(&all, "new_task_proposal");
    kept::<crate::task_proposals::TaskChangeProposal>(&all, "edit_proposal");
    kept::<crate::graduation::CapturedGraduationInput>(&all, "run_input");
    kept::<crate::graduation::AgentNote>(&all, "run_note");
    kept::<crate::graduation::FollowUp>(&all, "run_follow_up");
    kept::<crate::graduation::ProofRecord>(&all, "run_proof");
    kept::<crate::graduation::QueueIndexEntry>(&all, "queue_entry");
    kept::<crate::delivery::machine_state::overlay::DeliveryOverlay>(&all, "delivery_overlay");
    kept::<crate::factory::orchestrator::store::StateFile>(&all, "factory_state");
    kept::<crate::factory::brief::journal::JournalRecord>(&all, "journal_record");
    for name in ["plan_row_new", "plan_row_modify", "plan_row_drop"] {
        kept::<crate::map_plan::RowFields>(&all, name);
    }
    kept::<crate::map_plan::RowResult>(&all, "plan_row_result");
    kept::<crate::flow_validation::model::Item>(&all, "flow_item");
    kept::<crate::statistics::StatisticsEvent>(&all, "statistics_history");
    kept::<crate::layout::LayoutPreferences>(&all, "layout");
    kept::<crate::project_settings::GithubPendingClaim>(&all, "github_claim");
    kept::<crate::project_settings::ProjectConfig>(&all, "project_config");
}

// PVC-FR-ODXM: the places of the task texts and of their settings.
#[test]
fn the_stored_places_and_keys_keep_their_names() {
    assert_eq!(crate::storage_floor::TASKS_REL, ".synthesis/drafts");
    assert_eq!(crate::tasks::RECORD_FILE, "draft.toml");
    assert_eq!(crate::new_task_proposals::NEW_TASKS_DIR, "new-drafts");
    assert_eq!(crate::project_settings::TASK_TEMPLATE_KEY, "draftTemplate");
    assert!(crate::synthesis_store::MOVED.contains(&"drafts"));
}
