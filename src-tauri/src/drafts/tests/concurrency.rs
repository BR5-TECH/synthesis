//! Writes of one draft that run at the same time (DRS-FR-12, DRS-FR-25,
//! DRS-FR-10). The blocking commands run on a thread pool, so each
//! read-modify-write of a draft holds the lock of that draft.

use super::*;

// DRS-FR-11, DRS-FR-12, DRS-FR-25: a rename and a prompt save of one draft
// that run at the same time never leave two prompt files, and the record
// keeps the name of the rename.
#[test]
fn a_rename_and_a_prompt_save_at_the_same_time_leave_one_prompt_file() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let id = draft(root, "d");
    for round in 0..25 {
        let name = format!("name-{round}");
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let prompt = read_record(root, &id).unwrap().prompt_path.unwrap();
                barrier.wait();
                // A save that names the file of the earlier name is refused,
                // and never writes that file again.
                let _ = save_draft_file_impl(root, &id, &prompt, &format!("body {round}\n"));
            });
            scope.spawn(|| {
                barrier.wait();
                rename_draft_impl(root, &id, &name).unwrap();
            });
        });
        assert_eq!(files_in(root, &id), vec![format!("{name}.md")], "round {round}");
        let record = read_record(root, &id).unwrap();
        assert_eq!(record.name, name, "the stamp of the save keeps the new name");
        assert_eq!(record.prompt_path.as_deref(), Some(format!("{name}.md").as_str()));
    }
}

// DRS-FR-10, DRS-FR-12: a status change that runs beside a prompt save is
// not put back by the save's stamp of `updated_at`.
#[test]
fn a_status_change_beside_a_prompt_save_is_kept() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let id = draft(root, "d");
    for round in 0..25 {
        let status = if round % 2 == 0 { DraftStatus::Archived } else { DraftStatus::Active };
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                barrier.wait();
                save_draft_file_impl(root, &id, FIRST_FILE, &format!("body {round}\n")).unwrap();
            });
            scope.spawn(|| {
                barrier.wait();
                set_draft_status_impl(root, &id, status).unwrap();
            });
        });
        assert_eq!(read_record(root, &id).unwrap().status, status, "round {round}");
    }
}
