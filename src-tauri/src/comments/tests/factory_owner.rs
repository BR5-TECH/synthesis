//! The `factory` owner of a discussion: one Factory surface of the project
//! (CMS-FR-RPSZ, CMS-FR-JDDO, CMS-FR-36; `FDS-factory-discussions.md`
//! FDS-FR-WLNJ, FDS-FR-CNWP, FDS-FR-ZAOO, FDS-FR-GVRK).

use super::*;

const AT: &str = "2026-01-01T00:00:00Z";

fn target(surface: FactorySurface, subject: Option<&str>) -> DiscussionTarget {
    DiscussionTarget::Factory { surface, subject: subject.map(str::to_string) }
}

fn open_on(root: &crate::fs::RootFs, t: &DiscussionTarget) -> (Discussion, bool) {
    open_factory_discussion_in(root, t, "Opening.", Stamp { by: &human("raver119"), at: AT })
        .unwrap()
}

// CMS-FR-RPSZ, FDS-FR-WLNJ: the target is a tagged object with its surface
// and its subject, as the frontend sends it.
#[test]
fn factory_target_has_the_wire_shape_of_the_frontend() {
    let t = target(FactorySurface::ChangeRequest, Some("t1"));
    let json = serde_json::to_value(&t).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "kind": "factory", "surface": "change_request", "subject": "t1" })
    );
    let back: DiscussionTarget = serde_json::from_value(
        serde_json::json!({ "kind": "factory", "surface": "floor", "subject": null }),
    )
    .unwrap();
    assert_eq!(back, target(FactorySurface::Floor, None));
}

// FDS-FR-WLNJ: the subject is null for floor, roadmap, batch, and reconcile,
// and an id for each other surface.
#[test]
fn subject_must_match_the_surface() {
    for surface in [
        FactorySurface::Floor,
        FactorySurface::Roadmap,
        FactorySurface::Batch,
        FactorySurface::Reconcile,
    ] {
        assert!(validate_factory_target(&target(surface, None)).is_ok());
        assert_eq!(
            validate_factory_target(&target(surface, Some("x"))).unwrap_err(),
            ERR_INVALID_FACTORY_TARGET
        );
    }
    for surface in [
        FactorySurface::Feature,
        FactorySurface::ChangeRequest,
        FactorySurface::Run,
        FactorySurface::Failure,
        FactorySurface::Merge,
    ] {
        assert!(validate_factory_target(&target(surface, Some("t1"))).is_ok());
        assert!(validate_factory_target(&target(surface, None)).is_err());
        assert!(validate_factory_target(&target(surface, Some("  "))).is_err());
    }
}

// FDS-FR-LRPH: each surface has one role slot.
#[test]
fn each_surface_has_its_slot() {
    use FactorySurface as S;
    for s in [S::Floor, S::Batch, S::Run, S::Failure, S::Merge] {
        assert_eq!(s.slot(), FactorySlot::Floor);
    }
    for s in [S::Roadmap, S::Feature, S::ChangeRequest] {
        assert_eq!(s.slot(), FactorySlot::Planning);
    }
    assert_eq!(S::Reconcile.slot(), FactorySlot::Reconcile);
}

// FDS-FR-CNWP, CMS-FR-14: the open returns the most recent unresolved
// discussion, and opens one with a first comment where there is none.
#[test]
fn open_returns_the_unresolved_discussion_or_opens_one() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let t = target(FactorySurface::Run, Some("run/42#a"));
    let (first, created) = open_on(&root, &t);
    assert!(created);
    assert_eq!(first.target, t);
    assert!(first.fragment_target.is_none());
    assert_eq!(first.comments.len(), 1);
    let (again, created) = open_on(&root, &t);
    assert!(!created);
    assert_eq!(again.id, first.id);
    // A resolved discussion is not returned: a new one is opened.
    set_resolution_to(&root, first.log_ref(), &first.id, true, &human("a"), "2026-01-01T00:00:05Z")
        .unwrap();
    let (third, created) = open_on(&root, &t);
    assert!(created);
    assert_ne!(third.id, first.id);
    // Another subject is another discussion.
    let (other, _) = open_on(&root, &target(FactorySurface::Run, Some("run-2")));
    assert_ne!(other.id, third.id);
}

// FDS-FR-ZIGT: the Dashboard conversation is one and stays open. One that an older
// build resolved is not opened again.
#[test]
fn the_dashboard_conversation_is_permanent() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let by = human("a");
    let (floor, _) = open_on(&root, &DiscussionTarget::floor());
    let set = |id: &str, resolved| {
        set_resolution_to(&root, floor.log_ref(), id, resolved, &by, AT).map(|_| ())
    };
    assert_eq!(set(&floor.id, true).unwrap_err(), "discussion_is_permanent");
    let resolved = vec![(floor.id.clone(), EventBody::ThreadResolved)];
    let log = floor.log_ref();
    append_as_scoped(&root, log.scope, log.file_rel, &by, AT, resolved).unwrap();
    assert_eq!(set(&floor.id, false).unwrap_err(), "discussion_is_permanent");
    let (next, created) = open_on(&root, &DiscussionTarget::floor());
    assert!(created && next.id != floor.id);
}

// FDS-FR-GVRK, CMS-FR-36: the discussions live in the repository machine
// store, are listed with the others, and are found by their id.
#[test]
fn factory_discussions_are_stored_listed_and_found() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let t = target(FactorySurface::Merge, Some("t1"));
    let (opened, _) = open_on(&root, &t);
    assert!(dir.path().join("comments/factory/merge").is_dir());
    assert_eq!(stored_factory_targets(&root), vec![t.clone()]);
    assert_eq!(list_discussions_in(&root, &t).len(), 1);
    let all = list_all_discussions_in(&root, &root);
    assert!(all.iter().any(|i| i.discussion.id == opened.id && !i.owner_unavailable));
    assert_eq!(read_discussion_by_id(&root, &root, &opened.id).unwrap().target, t);
}

// CMS-FR-RPSZ: a fragment that names a factory owner is refused.
#[test]
fn a_fragment_of_a_factory_owner_is_refused() {
    let t = target(FactorySurface::Floor, None);
    let fragment =
        FragmentTarget { owner: t.clone(), path: "x".into(), start: 0, end: 1, quote: "x".into() };
    assert_eq!(validate_fragment(&t, &fragment).unwrap_err(), ERR_INVALID_FRAGMENT);
}

// CMS-FR-JDDO: a selection names only the fields of its shape, and only a
// factory comment carries one.
#[test]
fn a_selection_is_checked_against_its_shape_and_owner() {
    let floor = target(FactorySurface::Floor, None);
    let ok = parse_selection(&floor, Some(serde_json::json!({ "itemId": "t1", "runId": "r1" })))
        .unwrap();
    assert_eq!(ok.unwrap().item_id.as_deref(), Some("t1"));
    assert_eq!(
        parse_selection(&floor, Some(serde_json::json!({ "nodeId": "x" }))).unwrap_err(),
        ERR_MALFORMED_ATTACHMENT
    );
    let note = DiscussionTarget::Note { note_id: "n".into() };
    assert_eq!(
        parse_selection(&note, Some(serde_json::json!({ "itemId": "t1" }))).unwrap_err(),
        ERR_MALFORMED_ATTACHMENT
    );
    assert_eq!(parse_selection(&note, None).unwrap(), None);
    assert_eq!(parse_selection(&floor, Some(serde_json::json!({}))).unwrap(), None);
}

// CMS-FR-JDDO, FDS-FR-ZAOO: the comment records the selection, and the fold
// returns it with the comment.
#[test]
fn a_comment_records_its_selection() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let t = target(FactorySurface::Floor, None);
    let selection = FactorySelection { item_id: Some("t2".into()), ..FactorySelection::default() };
    let opening = Opening { body: "First".into(), attachments: Vec::new(), spoken_original: None };
    let (thread, first_id) = open_factory_thread_in(
        &root,
        &t,
        opening,
        Some(selection.clone()),
        Stamp { by: &human("a"), at: AT },
    )
    .unwrap();
    assert_eq!(thread.comments[0].id, first_id);
    assert_eq!(thread.comments[0].selection, Some(selection));
    let run = FactorySelection { run_id: Some("r9".into()), ..FactorySelection::default() };
    let parts = CommentParts {
        body: "Second".into(),
        quotes: Vec::new(),
        attachments: Vec::new(),
        spoken_original: None,
    };
    let (after, id) = add_comment_with_selection(
        &root,
        thread.log_ref(),
        &thread.id,
        parts,
        Some(run.clone()),
        Stamp { by: &human("a"), at: "2026-01-01T00:00:01Z" },
    )
    .unwrap();
    let added = after.comments.iter().find(|c| c.id == id).unwrap();
    assert_eq!(added.selection, Some(run));
    let wire = serde_json::to_value(added).unwrap();
    assert_eq!(wire["selection"], serde_json::json!({ "runId": "r9" }));
}

// FDS-FR-GVRK: a file name that `subject_key` does not write is no target.
#[test]
fn a_stray_log_name_is_no_target() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let (opened, _) = open_on(&root, &target(FactorySurface::Run, Some("é#1")));
    let folder = dir.path().join("comments/factory/run");
    for stray in ["sé.jsonl", "s+f.jsonl", "s4A.jsonl", "s4.jsonl", "notes.txt"] {
        std::fs::write(folder.join(stray), "").unwrap();
    }
    assert_eq!(stored_factory_targets(&root), vec![opened.target]);
}
