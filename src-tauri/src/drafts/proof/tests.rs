use super::*;
use crate::drafts::{create_draft_at_root, list_drafts_impl};
use crate::fs::RootFs;

fn record(run_id: &str) -> StoredProofRecord {
    StoredProofRecord {
        run_id: run_id.to_string(),
        run_name: "Retry".to_string(),
        run_created_at: "2026-01-01T00:00:00Z".to_string(),
        change: None,
        saved_at: "2026-01-01T00:05:00Z".to_string(),
    }
}

// DRS-FR-SIMY, POD-FR-YQXC: the proof stands beside `files/`, a later one
// replaces it, the draft stays consistent and its record stays as it was, and a
// draft that is not there takes nothing.
#[test]
fn a_draft_keeps_one_proof_beside_its_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let root = &RootFs::for_root(dir.path());
    let id = create_draft_at_root(root, Some("Retry")).unwrap().draft.id;
    let folder = crate::drafts::draft_dir(root, &id).unwrap();
    let before = std::fs::read(folder.join("draft.toml")).unwrap();
    assert_eq!(read_stored_proof(root, &id), None);

    write_stored_proof(root, &id, b"<html>one</html>", &record("g-1")).unwrap();
    write_stored_proof(root, &id, b"<html>two</html>", &record("g-2")).unwrap();

    let stored = read_stored_proof(root, &id).unwrap();
    assert_eq!(stored.page, b"<html>two</html>");
    assert_eq!(stored.record, record("g-2"));
    assert_eq!(std::fs::read(folder.join("draft.toml")).unwrap(), before);
    assert_eq!(find_stored_proofs(root), vec![(id.clone(), record("g-2"))]);
    assert!(!list_drafts_impl(root).drafts[0].inconsistent);

    let unknown = "1a2b3c4d5e6-0001-deadbeef";
    assert!(write_stored_proof(root, unknown, b"<html></html>", &record("g-3")).is_err());
    assert!(!folder.parent().unwrap().join(unknown).exists());
    // A record that cannot be written leaves the page as it was before.
    std::fs::remove_file(folder.join(PROOF_RECORD_FILE)).unwrap();
    std::fs::create_dir_all(folder.join(PROOF_RECORD_FILE).join("held")).unwrap();
    assert!(write_stored_proof(root, &id, b"<html>three</html>", &record("g-3")).is_err());
    assert_eq!(std::fs::read(folder.join(PROOF_PAGE_FILE)).unwrap(), b"<html>two</html>");
    std::fs::remove_file(folder.join(PROOF_PAGE_FILE)).unwrap();
    assert!(write_stored_proof(root, &id, b"<html>three</html>", &record("g-3")).is_err());
    assert!(!folder.join(PROOF_PAGE_FILE).exists());
    std::fs::remove_dir_all(folder.join(PROOF_RECORD_FILE)).unwrap();
    std::fs::write(folder.join(PROOF_PAGE_FILE), "<html>two</html>").unwrap();
    // A page with no record is no proof.
    assert_eq!(read_stored_proof_record(root, &id), None);
}
