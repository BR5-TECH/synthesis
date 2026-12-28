//! FOR-FR-EHHU: the task branches of the Factory are not work streams of the
//! author, so the listings of the author leave them out.

use std::collections::BTreeSet;

use tauri::{AppHandle, Runtime};

use super::store::{home, load, StateFile};

/// FOR-FR-EHHU: the stream ids of the task branches that the task records
/// name.
pub fn stream_ids_of(state: &StateFile) -> BTreeSet<String> {
    state.tasks.iter().filter_map(|task| task.stream_id.clone()).collect()
}

/// FOR-FR-EHHU: the stream ids of the task branches of the open project. A
/// project with no Factory state, and a state that cannot be read, name none.
pub fn task_branch_streams<R: Runtime>(app: &AppHandle<R>) -> BTreeSet<String> {
    home(app).and_then(|h| load(&h)).map(|state| stream_ids_of(&state)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factory::orchestrator::store::ItemWorkRecord;

    // FOR-FR-EHHU: each task record that holds a task branch names its stream.
    #[test]
    fn the_task_records_name_the_task_branch_streams() {
        let state = StateFile {
            tasks: vec![
                ItemWorkRecord {
                    item_id: "t1".into(),
                    stream_id: Some("w1".into()),
                    ..ItemWorkRecord::default()
                },
                ItemWorkRecord {
                    item_id: "t2".into(),
                    stream_id: None,
                    ..ItemWorkRecord::default()
                },
            ],
            ..StateFile::default()
        };
        assert_eq!(stream_ids_of(&state).into_iter().collect::<Vec<_>>(), vec!["w1".to_string()]);
    }
}
