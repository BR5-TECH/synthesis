//! The `document` owner of a discussion: one document of the Documents
//! collection (CMS-FR-LHUM, CMS-FR-RJWN, CMS-FR-NORF, CMS-FR-GGQZ, CMS-FR-VETN,
//! CMS-FR-NDGE, CMS-FR-84).

use super::*;

const DOC: &str = "doc-0123456789abcdef0123456789abcdef";
const AT: &str = "2026-01-01T00:00:00Z";

fn document() -> DiscussionTarget {
    DiscussionTarget::Document { document_id: DOC.into() }
}

fn fragment(start: usize, end: usize) -> FragmentTarget {
    FragmentTarget { owner: document(), path: DOC.into(), start, end, quote: "x".into() }
}

fn open_on(
    root: &crate::fs::RootFs,
    fragment: Option<FragmentTarget>,
    attachments: Vec<AttachmentInput>,
) -> Result<Discussion, String> {
    open_discussion_in(
        root,
        root,
        &document(),
        fragment,
        "body".into(),
        attachments,
        Stamp { by: &human("raver119"), at: AT },
    )
}

/// Every file below `dir`, relative to it.
fn files_below(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path.strip_prefix(dir).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    out.sort();
    out
}

// CMS-FR-LHUM: the owner names the document id, and its wire shape is
// `{ kind: "document", documentId }`.
#[test]
fn a_document_owner_names_its_document_id_on_the_wire() {
    let json = serde_json::to_value(document()).expect("json");
    assert_eq!(json, serde_json::json!({ "kind": "document", "documentId": DOC }));
    let back: DiscussionTarget = serde_json::from_value(json).expect("back");
    assert_eq!(back, document());
    assert_eq!(back.document_owner(), Some(DOC));
    assert_eq!(DiscussionTarget::Map.document_owner(), None);
}

// CMS-FR-RJWN: whole-document discussions are in `discussion.jsonl` and
// fragment discussions in `fragments.jsonl`, in the document's own folder of
// the store, with the attachments beside them.
#[test]
fn a_document_owners_logs_live_in_its_own_folder() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let whole = open_on(&root, None, Vec::new()).expect("whole");
    let pinned = open_on(&root, Some(fragment(0, 4)), vec![inline_png("a.png", b"\x89PNG")])
        .expect("fragment");
    let second = open_on(&root, Some(fragment(8, 9)), Vec::new()).expect("second fragment");
    let folder = dir.path().join(format!("comments/documents/{DOC}"));
    assert!(folder.join("discussion.jsonl").is_file());
    assert!(folder.join("fragments.jsonl").is_file());
    assert!(folder.join("attachments").is_dir());
    let logs: Vec<String> =
        files_below(&folder).into_iter().filter(|f| f.ends_with(".jsonl")).collect();
    assert_eq!(logs, ["discussion.jsonl", "fragments.jsonl"], "one fragment log for the document");
    let listed = list_discussions_in(&root, &document());
    let ids: Vec<&str> = listed.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, [pinned.id.as_str(), second.id.as_str(), whole.id.as_str()]);
    assert_eq!(listed[0].fragment_target.as_ref().map(|f| f.path.as_str()), Some(DOC));
    assert!(listed.iter().all(|d| d.target == document()));
    assert!(matches!(pinned.comments[0].attachments[0], Attachment::Blob { .. }));
}

// CMS-FR-RJWN / CMS-FR-XWDA: a question set of a whole-document discussion is
// stored in the document's own folder.
#[test]
fn a_document_discussions_question_set_lives_in_its_folder() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let whole = open_on(&root, None, Vec::new()).expect("whole");
    let reference = discussion_ref_of(&whole).expect("a whole-target discussion");
    assert_eq!(reference, DiscussionRef::Document { document_id: DOC.into() });
    let path = reference.thread_ref().scope.question_set_path(&root, &whole.id).expect("path");
    assert_eq!(
        path,
        dir.path().join(format!("comments/documents/{DOC}/question-sets/{}.json", whole.id))
    );
    let pinned = open_on(&root, Some(fragment(0, 2)), Vec::new()).expect("fragment");
    assert_eq!(discussion_ref_of(&pinned), None);
}

// CMS-FR-LHUM / CMS-FR-36: a document discussion takes a comment, a
// resolution, and a reopening as every other owner's does.
#[test]
fn a_document_discussion_takes_comments_and_resolution() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    for fragment in [None, Some(fragment(0, 4))] {
        let thread = open_on(&root, fragment, Vec::new()).expect("opened");
        let by = human("raver119");
        let commented = add_comment_to(
            &root,
            thread.log_ref(),
            &thread.id,
            "more".into(),
            Vec::new(),
            Vec::new(),
            Stamp { by: &by, at: "2026-01-01T00:00:01Z" },
        )
        .expect("comment");
        assert_eq!(commented.comments.len(), 2);
        let (resolved, appended) =
            set_resolution_to(&root, thread.log_ref(), &thread.id, true, &by, AT).expect("res");
        assert!(appended && resolved.resolved);
        let (reopened, _) =
            set_resolution_to(&root, thread.log_ref(), &thread.id, false, &by, AT).expect("re");
        assert!(!reopened.resolved);
    }
}

// CMS-FR-NDGE: a document fragment discussion moves on the terms of an artifact
// owner's, in its own log.
#[test]
fn a_document_fragment_moves_like_an_artifact_fragment() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let thread = open_on(&root, Some(fragment(0, 4)), Vec::new()).expect("opened");
    let (moved, appended) = move_fragment_to(
        &root,
        thread.log_ref(),
        &thread.id,
        fragment(10, 14),
        &human("raver119"),
        "2026-01-01T00:00:02Z",
    )
    .expect("moved");
    assert!(appended);
    assert_eq!(moved.fragment_target.as_ref().map(|f| (f.start, f.end)), Some((10, 14)));
    assert_eq!(
        list_discussions_in(&root, &document())[0].fragment_target.as_ref().map(|f| f.start),
        Some(10)
    );
}

// CMS-FR-84: the path of a document fragment is the document id; another path,
// another owner, and an empty range are refused.
#[test]
fn a_document_fragment_path_is_the_document_id() {
    assert!(validate_fragment(&document(), &fragment(0, 2)).is_ok());
    for bad in ["", "a.md", "doc-ffffffffffffffffffffffffffffffff"] {
        let other = FragmentTarget { path: bad.into(), ..fragment(0, 2) };
        assert_eq!(
            validate_fragment(&document(), &other),
            Err(ERR_INVALID_FRAGMENT.to_string()),
            "{bad}"
        );
    }
    assert_eq!(validate_fragment(&document(), &fragment(3, 3)), Err(ERR_INVALID_FRAGMENT.into()));
    let other_owner = FragmentTarget {
        owner: DiscussionTarget::Draft { draft_id: "d".into() },
        ..fragment(0, 2)
    };
    assert_eq!(validate_fragment(&document(), &other_owner), Err(ERR_INVALID_FRAGMENT.into()));
}

// CMS-FR-NORF: only `doc-` and exactly 32 lowercase hexadecimal characters is a
// document id. Any other id is refused with `document_not_found` and nothing is
// written.
#[test]
fn a_malformed_document_id_is_refused_and_nothing_is_written() {
    assert!(is_document_id(DOC));
    let bad = [
        "..",
        "doc-..",
        "doc-0123456789ABCDEF0123456789ABCDEF",
        "doc-0123456789abcdef0123456789abcde",
        "doc-0123456789abcdef0123456789abcdef0",
        "0123456789abcdef0123456789abcdef",
        "dox-0123456789abcdef0123456789abcdef",
        "doc-0123456789abcdef0123456789abcdeg",
        "doc-0123456789abcdef/123456789abcdef",
        "",
    ];
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    for id in bad {
        assert!(!is_document_id(id), "{id}");
        let target = DiscussionTarget::Document { document_id: id.into() };
        let fragment = FragmentTarget { owner: target.clone(), path: id.into(), ..fragment(0, 2) };
        for fragment in [None, Some(fragment)] {
            assert_eq!(
                open_discussion_in(
                    &root,
                    &root,
                    &target,
                    fragment,
                    "b".into(),
                    Vec::new(),
                    Stamp { by: &human("r"), at: AT },
                )
                .map(|_| ()),
                Err(ERR_DOCUMENT_NOT_FOUND.to_string()),
                "{id}"
            );
        }
        assert_eq!(require_document_id(&target), Err(ERR_DOCUMENT_NOT_FOUND.to_string()));
        assert!(list_discussions_in(&root, &target).is_empty());
        assert_eq!(
            LogScope::DocumentDiscussion { document_id: id }.log_path(&root, ""),
            Err(ERR_DOCUMENT_NOT_FOUND.to_string())
        );
    }
    assert!(files_below(dir.path()).is_empty(), "nothing was written");
    assert_eq!(require_document_id(&document()), Ok(()));
    assert_eq!(require_document_id(&DiscussionTarget::Map), Ok(()));
}

// CMS-FR-GGQZ: an open of a document id that the collection does not hold is
// refused with `document_not_found`; an id it holds passes, and the check
// applies to document owners alone.
#[test]
fn an_open_of_a_document_not_in_the_collection_is_refused() {
    assert_eq!(require_document_owner(&document(), |_| false), Err(ERR_DOCUMENT_NOT_FOUND.into()));
    assert_eq!(require_document_owner(&document(), |id| id == DOC), Ok(()));
    let malformed = DiscussionTarget::Document { document_id: "..".into() };
    assert_eq!(require_document_owner(&malformed, |_| true), Err(ERR_DOCUMENT_NOT_FOUND.into()));
    let artifact = DiscussionTarget::Artifact { artifact_id: "a.md".into() };
    assert_eq!(require_document_owner(&artifact, |_| false), Ok(()));
}

// CMS-FR-61 / CMS-FR-RJWN: `read_discussion_by_id` finds a document discussion,
// whole and fragment alike.
#[test]
fn a_document_discussion_is_found_by_id() {
    let store_dir = temp_root();
    let worktree_dir = temp_root();
    let store = crate::fs::RootFs::for_root(store_dir.path());
    let worktree = crate::fs::RootFs::for_root(worktree_dir.path());
    let whole = open_on(&store, None, Vec::new()).expect("whole");
    let pinned = open_on(&store, Some(fragment(1, 3)), Vec::new()).expect("fragment");
    for thread in [&whole, &pinned] {
        let found = read_discussion_by_id(&store, &worktree, &thread.id).expect("found");
        assert_eq!(found.target, document());
        assert_eq!(found.fragment_target, thread.fragment_target);
    }
    assert_eq!(stored_document_owners(&store), vec![DOC.to_string()]);
}

// CMS-FR-32 / CMS-FR-40 / CMS-FR-VETN: `list_all_discussions` lists a document
// owner's discussions, and the owner is unavailable exactly where its id is not
// an available document of the collection.
#[test]
fn list_all_marks_a_document_owner_unavailable_when_not_available() {
    let store_dir = temp_root();
    let worktree_dir = temp_root();
    let store = crate::fs::RootFs::for_root(store_dir.path());
    let worktree = crate::fs::RootFs::for_root(worktree_dir.path());
    let whole = open_on(&store, None, Vec::new()).expect("whole");
    let pinned = open_on(&store, Some(fragment(1, 3)), Vec::new()).expect("fragment");
    let ids = |items: &[DiscussionListItem]| {
        let mut ids: Vec<String> = items.iter().map(|i| i.discussion.id.clone()).collect();
        ids.sort();
        ids
    };
    let mut expected = vec![whole.id.clone(), pinned.id.clone()];
    expected.sort();

    let available: std::collections::HashSet<String> = [DOC.to_string()].into();
    let listed = list_all_discussions_with_documents_in(&store, &worktree, &available);
    assert_eq!(ids(&listed), expected);
    assert!(listed.iter().all(|i| !i.owner_unavailable));

    let other: std::collections::HashSet<String> =
        ["doc-ffffffffffffffffffffffffffffffff".to_string()].into();
    let listed = list_all_discussions_with_documents_in(&store, &worktree, &other);
    assert_eq!(ids(&listed), expected, "the logs are kept and still listed");
    assert!(listed.iter().all(|i| i.owner_unavailable));
    assert!(list_all_discussions_in(&store, &worktree).iter().all(|i| i.owner_unavailable));
}

// CMS-FR-RJWN: a document's logs sit in a subfolder of the comments folder, so
// the top-level walk of the artifact logs does not read them.
#[test]
fn a_document_owners_logs_stay_out_of_the_artifact_walk() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    open_on(&root, None, Vec::new()).expect("whole");
    open_on(&root, Some(fragment(0, 1)), Vec::new()).expect("fragment");
    assert!(list_all_artifact_discussions_in(&root, &root).is_empty());
}

// CMS-FR-VETN: a folder under `comments/documents/` whose name is not a
// document id is no document owner.
#[test]
fn a_stray_folder_is_no_document_owner() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    std::fs::create_dir_all(dir.path().join("comments/documents/not-a-document")).unwrap();
    std::fs::create_dir_all(dir.path().join(format!("comments/documents/{DOC}"))).unwrap();
    assert_eq!(stored_document_owners(&root), vec![DOC.to_string()]);
}

// CMS-FR-RJWN / CMS-FR-49: an attachment of a document discussion, whole or
// fragment, is read back from the document's folder through the discussion id.
#[test]
fn a_document_discussions_attachment_is_read_back() {
    let store_dir = temp_root();
    let worktree_dir = temp_root();
    let store = crate::fs::RootFs::for_root(store_dir.path());
    let worktree = crate::fs::RootFs::for_root(worktree_dir.path());
    for fragment in [None, Some(fragment(0, 2))] {
        let opened =
            open_on(&store, fragment, vec![inline_png("a.png", b"\x89PNG-doc")]).expect("opened");
        let found = read_discussion_by_id(&store, &worktree, &opened.id).expect("found");
        let Attachment::Blob { digest, .. } = &found.comments[0].attachments[0] else {
            panic!("a stored blob");
        };
        let content =
            read_attachment_in(&store, attachment_scope(&found), &found, digest).expect("read");
        assert_eq!(content.data, b64(b"\x89PNG-doc"));
        assert_eq!(content.filename, "a.png");
        assert!(store_dir
            .path()
            .join(format!("comments/documents/{DOC}/attachments/{digest}"))
            .is_file());
    }
}
