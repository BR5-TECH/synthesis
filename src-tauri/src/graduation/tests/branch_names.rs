//! The run records after the migration renamed the stream branches
//! (`SBM-synthesis-migration.md` SBM-FR-NZVI).

use super::*;
use crate::graduation::store;

// SBM-FR-NZVI: a record that cannot be read gives a WARN and does not stop the
// next one. The update time of a renamed run stays.
#[test]
fn an_unreadable_record_does_not_stop_the_next_one_and_the_update_time_stays() {
    const THEN: &str = "2026-01-01T08:00:00Z";
    let fx = Fixture::new();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let stream = fx.stream("editor");
    let broken = fx.enqueue(&stream, "first");
    let mut run = fx.enqueue(&stream, "second");
    let fs = store::store_fs(&fx.app).unwrap();
    let base = store::store_base(&fx.app).unwrap();
    run.target_branch = Some("synthesis/a".into());
    run.updated_at = THEN.into();
    store::write_run_record(&fs, &base, &run).unwrap();
    std::fs::write(base.record(&broken.id), "not = [ toml").unwrap();

    crate::graduation::on_branches_renamed(
        &fx.app,
        &[("synthesis/a".into(), "synthesis-work/a".into())],
    );

    let after = store::read_run_record(&fs, &base, &run.id).unwrap();
    assert_eq!(after.target_branch.as_deref(), Some("synthesis-work/a"));
    assert_eq!(after.updated_at, THEN, "a rename is no move of the run");
    let filter = serde_json::from_value(serde_json::json!({ "query": broken.id })).unwrap();
    let records = crate::logging::BUFFER.query(&filter, None, 5000).unwrap().records;
    let warned = records.iter().filter(|record| {
        record.level == crate::logging::LogLevel::Warn
            && record.message == "a run record could not take its new branch name"
    });
    assert_eq!(warned.count(), 1);
}
