//! The work that a rename of the stream branches must not meet (SBM-FR-CWBS).

use crate::graduation::GraduationState;
use crate::log_fields;
use crate::logging::Fields;
use crate::project_scope::ProjectStores as _;
use crate::streams::{Reconciliation, StreamState};

/// Work that this process does now in the open project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveWork {
    /// A loop is inside the named run.
    Run(String),
    StreamUpdate,
    Pull,
}

impl LiveWork {
    /// SBM-FR-VKTD: what the record of the blocker names.
    pub fn fields(&self, blocker: &str) -> Fields {
        match self {
            Self::Run(run_id) => {
                log_fields! { "blocker" => blocker, "work" => "run", "run_id" => run_id.clone() }
            }
            Self::StreamUpdate => log_fields! { "blocker" => blocker, "work" => "stream_update" },
            Self::Pull => log_fields! { "blocker" => blocker, "work" => "pull" },
        }
    }
}

/// The live work of the open project, if there is any.
///
/// Read from the claims that this process holds in memory. The stored state of
/// a run says what the run holds and not that an agent works in it: a `failed`
/// run, or a run that a stopped process left in `working`, never ends by itself.
pub fn live_work<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<LiveWork> {
    if let Some(run_id) =
        app.try_project_store::<GraduationState>().and_then(|state| state.live_run())
    {
        return Some(LiveWork::Run(run_id));
    }
    match app.try_project_store::<StreamState>()?.live_reconciliation()? {
        Reconciliation::Update => Some(LiveWork::StreamUpdate),
        Reconciliation::Pull => Some(LiveWork::Pull),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // SBM-FR-VKTD: each kind of work has its own words in the record.
    #[test]
    fn the_record_names_each_kind_of_work() {
        for (work, name, run_id) in [
            (LiveWork::Run("g1".into()), "run", Some("g1")),
            (LiveWork::StreamUpdate, "stream_update", None),
            (LiveWork::Pull, "pull", None),
        ] {
            let fields = work.fields("run_active");
            assert_eq!(fields.get("work"), Some(&serde_json::json!(name)));
            assert_eq!(fields.get("run_id").and_then(|id| id.as_str()), run_id, "{name}");
            assert_eq!(fields.get("blocker"), Some(&serde_json::json!("run_active")));
        }
    }

    // SBM-FR-CWBS: an update is live from the claim of its job, and a pull is
    // live while it holds the repository.
    #[test]
    fn a_stream_update_and_a_pull_are_live_until_they_end() {
        let state = StreamState::default();
        assert_eq!(state.live_reconciliation(), None);
        assert!(state.claim_update_job("w1"));
        assert_eq!(state.live_reconciliation(), Some(Reconciliation::Update));
        state.release_update_job("w1");
        let hold = state.begin_repository_update("pull:x", Reconciliation::Pull).expect("free");
        assert_eq!(state.live_reconciliation(), Some(Reconciliation::Pull));
        drop(hold);
        assert_eq!(state.live_reconciliation(), None);
    }
}
