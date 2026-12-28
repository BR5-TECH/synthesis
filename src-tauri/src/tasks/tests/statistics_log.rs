//! The statistics log goes with the task (DRS-FR-ZLBK), and the assets
//! folder a task is created holding (DRS-TS36, DRS-TS08).

use super::*;

// -----------------------------------------------------------------------
// The statistics log goes with the task (DRS-FR-ZLBK)
// -----------------------------------------------------------------------

/// DRS-FR-ZLBK, DRS-FR-21: deleting a task removes its statistics log and no other's,
/// and a log that is already missing causes no error.
#[test]
fn drs_ts_xkqm_deleting_a_task_takes_its_statistics_log_and_leaves_every_other() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let doomed = task(root, "doomed");
    let kept = task(root, "kept");

    for id in [&doomed, &kept] {
        crate::statistics::append_events(
            root,
            id,
            &[crate::statistics::Pending::now(crate::statistics::EventBody::ProposalDecision {
                proposal_id: format!("p-{id}"),
                decision: crate::statistics::Decision::Accepted,
            })],
        )
        .unwrap();
    }
    let kept_log = dir.path().join(crate::statistics::STATISTICS_REL).join(format!("{kept}.jsonl"));
    let kept_before = std::fs::read_to_string(&kept_log).unwrap();

    delete_task_impl(root, root, &doomed).unwrap();

    assert!(task_dir(root, &doomed).is_err());
    assert!(
        !dir.path()
            .join(crate::statistics::STATISTICS_REL)
            .join(format!("{doomed}.jsonl"))
            .exists(),
        "the task's statistics log went with it",
    );
    // No statistics file for that id remains anywhere in the project.
    assert!(!dir.path().join(TASKS_REL).join(format!("{doomed}.jsonl")).exists(),);
    assert_eq!(std::fs::read_to_string(&kept_log).unwrap(), kept_before);

    // A task whose log is already missing deletes without an error.
    let bare = task(root, "bare");
    delete_task_impl(root, root, &bare).unwrap();
    assert!(task_dir(root, &bare).is_err());
}

/// DRS-FR-ZLBK, DRS-FR-21: an event queued before a deletion never brings the log back.
///
/// Statistics recording is asynchronous (per
/// `DSS-task-statistics-storage.md` DSS-FR-TUMX), so a graduation
/// operation or a conversational turn that settles while its task is being
/// deleted reaches the writer after the log has gone. Nothing anywhere
/// cleans a resurrected log up — the graduation gates skip the folder
/// deliberately — so the append is what has to refuse.
#[test]
fn drs_ts_xkqm_a_late_event_never_resurrects_a_deleted_tasks_log() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let doomed = task(root, "doomed");
    let event = crate::statistics::Pending::now(crate::statistics::EventBody::ProposalDecision {
        proposal_id: "p-late".to_string(),
        decision: crate::statistics::Decision::Accepted,
    });
    crate::statistics::append_events(root, &doomed, std::slice::from_ref(&event)).unwrap();

    delete_task_impl(root, root, &doomed).unwrap();
    let log = dir.path().join(crate::statistics::STATISTICS_REL).join(format!("{doomed}.jsonl"));
    assert!(!log.exists());

    // The event the writer was still holding, delivered through the same
    // path production delivers it on. The task is gone, so it lands
    // nowhere and the log stays gone.
    crate::statistics::append_for_existing_task(root, root, &doomed, std::slice::from_ref(&event));
    assert!(!log.exists(), "an append for a task that no longer exists must create nothing",);

    // And a task that does still exist is unaffected by the same guard.
    let kept = task(root, "kept");
    crate::statistics::append_for_existing_task(root, root, &kept, std::slice::from_ref(&event));
    assert!(dir
        .path()
        .join(crate::statistics::STATISTICS_REL)
        .join(format!("{kept}.jsonl"))
        .exists());
}

/// DRS-FR-ZLBK: the log is removed **before** the folder, which is what
/// makes the operation retryable — a failure at either step leaves the
/// task's record on disk and the same call repeated completes what is left.
#[test]
fn drs_ts_pghu_the_deletion_order_is_the_log_and_then_the_folder() {
    let source = include_str!("../../tasks.rs");
    let body = source.split_once("pub fn delete_task_impl").expect("the deletion").1;
    let statistics_at = body.find("delete_task_statistics").expect("the statistics log is removed");
    let folder_at = body.find("delete_under").expect("the folder is removed");
    assert!(
        statistics_at < folder_at,
        "the log is removed first, so a repeated call completes what is left",
    );
    // DRS-FR-WNTA: the task's review threads go before the folder too, and
    // both removals are scoped to the one stable id.
    let comments_at = body.find("delete_task_comments").expect("the review threads are removed");
    assert!(comments_at < folder_at, "the threads are removed first");
    assert!(body[..folder_at].contains("delete_task_statistics(store, id)"));
    assert!(body[..folder_at].contains("delete_task_comments(store, id)"));
}

/// DRS-FR-04, DRS-FR-11, DRS-FR-15, DRS-FR-21, DRS-FR-40: a task's directory holds exactly the seven entries DRS-FR-01
/// names, `assets/` among them and empty; storing an image leaves the single
/// prompt of DRS-FR-11 untouched; and the whole directory goes on a delete.
#[test]
fn drs_ts36_a_tasks_directory_holds_an_empty_assets_folder_and_nothing_else() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let id = task(root, "d");
    let home = root.join(TASKS_REL).join(&id);

    let mut entries: Vec<String> = std::fs::read_dir(&home)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    entries.sort();
    assert_eq!(
        entries,
        vec![
            ASSETS_DIR.to_string(),
            RECORD_FILE.to_string(),
            FILES_DIR.to_string(),
            HISTORY_DIR.to_string(),
            PROPOSALS_DIR.to_string(),
        ]
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>(),
    );
    assert_eq!(std::fs::read_dir(home.join(ASSETS_DIR)).unwrap().count(), 0, "scaffolded empty",);

    // DRS-FR-11 / DRS-FR-15: an image the prompt embeds is the task's
    // material rather than a second prompt file, so `files/` still holds
    // exactly one file and the task is still consistent.
    let asset = crate::task_assets::store_image_impl(
        root,
        &id,
        "image/png",
        Some("a.png"),
        "iVBORw0KGgo=",
        &|_: &str| {},
    )
    .unwrap();
    save_task_file_impl(root, &id, "d.md", &format!("![a]({})\n", asset.reference)).unwrap();
    assert_eq!(std::fs::read_dir(home.join(FILES_DIR)).unwrap().count(), 1);
    assert!(!listed(root)[0].inconsistent);
    assert!(open_task_impl(root, &id).is_ok());

    // DRS-FR-40: a "not found" for an id no task carries, and no directory
    // was created anywhere under the tasks root to answer it.
    let before = std::fs::read_dir(root.join(TASKS_REL)).unwrap().count();
    assert!(task_assets_dir(root, "0000000000-0000-00000000").is_err());
    assert_eq!(std::fs::read_dir(root.join(TASKS_REL)).unwrap().count(), before);

    delete_task_impl(root, root, &id).unwrap();
    assert!(!home.exists(), "the whole directory including assets/ is gone");
}

/// DRS-FR-11, DRS-FR-15, DRS-FR-21: a task carrying images under `assets/` is **not**
/// inconsistent — the test of DRS-FR-15 is over `files/` alone.
#[test]
fn drs_ts08_images_under_assets_never_make_a_task_inconsistent() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let id = task(root, "pictures");
    for _ in 0..4 {
        crate::task_assets::store_image_impl(
            root,
            &id,
            "image/png",
            Some("a.png"),
            "iVBORw0KGgo=",
            &|_: &str| {},
        )
        .unwrap();
    }
    let summary = listed(root).into_iter().find(|d| d.id == id).unwrap();
    assert!(!summary.inconsistent);
    assert!(open_task_impl(root, &id).is_ok());
    assert!(load_task_file_impl(root, &id, "pictures.md").is_ok());
}
