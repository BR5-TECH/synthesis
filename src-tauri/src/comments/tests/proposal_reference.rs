//! Proposal references on a comment (CMS-FR-60, CMS-FR-66).

use super::*;

// -----------------------------------------------------------------------
// CMS-FR-42, CMS-FR-48, CMS-FR-49 / CMS-FR-50 — the proposal reference (CMS-FR-60)
// -----------------------------------------------------------------------

/// The invariant that protects an accept-this-rewrite control: a reference
/// the frontend could compose would let a surface offer the author a control
/// that applies text no agent ever proposed.
#[test]
fn no_frontend_route_can_put_a_proposal_reference_on_a_comment() {
    const THIS: &str = include_str!("../commands.rs");
    const MODEL: &str = include_str!("../model.rs");

    // Every `#[tauri::command]` in this module that takes attachments takes
    // `AttachmentInput`, never the stored `Attachment` — so no frontend call
    // can hand in a value of the shape a `proposal` reference has. Checked
    // over the source rather than the handler list, because it is the
    // *parameter type* that is the guarantee.
    let this = THIS.replace("#[project_scope_macros::blocking_command]", "#[tauri::command]");
    let commands: Vec<&str> = this.split("#[tauri::command]").skip(1).collect();
    assert!(!commands.is_empty(), "the scan finds the commands of this module");
    for command in commands {
        let signature = command.split_once('{').map(|(head, _)| head).unwrap_or(command);
        assert!(
            !signature.contains("Vec<Attachment>") && !signature.contains(": Attachment"),
            "a command takes a stored Attachment rather than an AttachmentInput \
             (CMS-FR-60): {signature}",
        );
    }

    // And `AttachmentInput` — the only shape a caller supplies — has no
    // variant that could produce one.
    let input = MODEL
        .split_once("pub enum AttachmentInput")
        .expect("the input enum")
        .1
        .split_once("\n}")
        .expect("its body")
        .0;
    // CMS-FR-43 / CMS-FR-TQVB / CMS-FR-KAXQ / CMS-FR-LIBT / CMS-FR-MTUL:
    // `proposal_hunk`, `new_task_subject`, and `new_change_subject` are the
    // reference kinds a caller may supply, and none is a proposal reference.
    let variants = input_variants(input);
    assert_eq!(
        variants,
        vec![
            "Url",
            "Inline",
            "ProposalHunk",
            // CMS-FR-LHGM, CMS-FR-DRQX: inputs that the append always refuses.
            "DecisionCards",
            "WorkQueue",
            "DriftCheck",
            "NewTaskSubject",
            "NewChangeSubject",
            "MapNode",
        ],
        "{input}"
    );
    // CMS-FR-OIUO: `map_node` is the one more reference kind a caller may
    // supply. It names a node of the Map, and no proposal.
    // CMS-FR-QLMV / CMS-FR-QYGP / CMS-FR-OKDW / CMS-FR-QVZP: nor a change
    // proposal reference, an export request, or a change action request.
    assert!(
        !variants.iter().any(|v| *v == "Proposal"
            || *v == "PromptProposal"
            || *v == "NewTaskProposal"
            || *v == "ChangeProposal"
            || *v == "NewChangeProposal"
            || *v == "ExportRequest"
            || *v == "ChangeActionRequest"),
        "AttachmentInput has no proposal variant (CMS-FR-60): {input}",
    );
}

// CMS-FR-42 / CMS-FR-QVZP / CMS-FR-OIUO / CMS-FR-RWQQ: a stored attachment is
// one of the listed kinds, `change_action_request`, `agent_surface`, and
// the two Map kinds among them, and each has its wire kind.
#[test]
fn a_stored_attachment_is_one_of_the_listed_kinds() {
    const MODEL: &str = include_str!("../model.rs");
    let body = MODEL
        .split_once("pub enum Attachment {")
        .expect("the stored enum")
        .1
        .split_once("\n}")
        .expect("its body")
        .0;
    let variants = input_variants(body);
    assert_eq!(
        variants,
        vec![
            "Url",
            "Blob",
            "Proposal",
            "PromptProposal",
            "ChangeProposal",
            "ProposalHunk",
            "NewTaskProposal",
            "NewTaskSubject",
            "NewChangeProposal",
            "NewChangeSubject",
            "ExportRequest",
            "AgentSurface",
            "ChangeActionRequest",
            "RunStartProposal",
            "DecisionCards",
            "WorkQueue",
            "DriftCheck",
            "MapNode",
            "MapPlanProposal",
            "Synthesis",
            "Advisors",
        ],
        "{body}"
    );
    let wire = serde_json::to_value(Attachment::ChangeActionRequest {
        request_id: "r1".into(),
        stream_id: "s1".into(),
        change: "add-auth".into(),
        action: "apply".into(),
    })
    .expect("json");
    assert_eq!(
        wire,
        serde_json::json!({
            "kind": "changeActionRequest",
            "requestId": "r1",
            "streamId": "s1",
            "change": "add-auth",
            "action": "apply",
        })
    );
    let wire =
        serde_json::to_value(Attachment::AgentSurface { surface_id: "s1".into() }).expect("json");
    assert_eq!(wire, serde_json::json!({ "kind": "agentSurface", "surfaceId": "s1" }));
    // CMS-FR-WRGQ.
    let wire = serde_json::to_value(Attachment::RunStartProposal { item_ids: vec!["t1".into()] })
        .expect("json");
    assert_eq!(wire, serde_json::json!({ "kind": "runStartProposal", "itemIds": ["t1"] }));
    // CMS-FR-LHGM.
    let items = vec![DecisionCardItem { inbox_id: "i1".into(), title: "Merge?".into() }];
    let wire = serde_json::to_value(Attachment::DecisionCards { items }).expect("json");
    let item = serde_json::json!({ "inboxId": "i1", "title": "Merge?" });
    assert_eq!(wire, serde_json::json!({ "kind": "decisionCards", "items": [item] }));
    // CMS-FR-ZTEP.
    let wire = serde_json::to_value(Attachment::WorkQueue).expect("json");
    assert_eq!(wire, serde_json::json!({ "kind": "workQueue" }));
    // CMS-FR-DRQX.
    let card = Attachment::DriftCheck { check_id: "dc1".into(), request: "Is it true?".into() };
    let wire = serde_json::to_value(card).expect("json");
    let expected =
        serde_json::json!({ "kind": "driftCheck", "checkId": "dc1", "request": "Is it true?" });
    assert_eq!(wire, expected);
}

// CMS-FR-MKEV: the Synthesis participant is one fixed agent participant:
// `synthesis`, `Synthesis`, an empty title, and no model.
#[test]
fn the_synthesis_participant_is_fixed() {
    assert_eq!(
        Participant::synthesis(),
        Participant::Agent {
            agent_id: "synthesis".into(),
            handle: "Synthesis".into(),
            model: None,
            title: Some(String::new()),
        }
    );
    let wire = serde_json::to_value(Participant::synthesis()).expect("json");
    assert_eq!(wire["agentId"], "synthesis");
    assert_eq!(wire["handle"], "Synthesis");
    assert!(wire.get("model").is_none());
}

#[test]
fn a_proposal_reference_folds_holds_no_content_and_is_served_by_nothing() {
    let dir = temp_root();
    let root = fsa::RootFs::for_root(dir.path());
    std::fs::write(dir.path().join("spec.md"), "hello there").unwrap();
    let thread = open_artifact_fragment_in(
        &root,
        "spec.md",
        anchor(0, 5, "hello"),
        "@arch what would you change?".into(),
        Vec::new(),
        &human("ada"),
        "2026-01-01T00:00:00Z",
    )
    .unwrap();

    append_agent_comment_with(
        &root,
        ThreadRef::artifact("spec.md"),
        &thread.id,
        "c-proposal".into(),
        "Leads with the point.".into(),
        vec![Attachment::Proposal {
            proposal_id: "p1".into(),
            task_id: "d1".into(),
            path: "ui/spec.md".into(),
            update: None,
        }],
        Stamp { by: &agent("a1", "arch"), at: "2026-01-01T00:01:00Z" },
    )
    .expect("appended");

    let folded = list_fragment_discussions_in(&root, "spec.md")
        .into_iter()
        .find(|t| t.id == thread.id)
        .expect("thread");
    let posted = folded.comments.last().expect("the agent's comment");
    assert_eq!(posted.id, "c-proposal", "the caller's id is what was written");
    match &posted.attachments[0] {
        Attachment::Proposal { proposal_id, task_id, path, .. } => {
            assert_eq!(proposal_id, "p1");
            assert_eq!(task_id, "d1");
            assert_eq!(path, "ui/spec.md");
        }
        other => panic!("expected a proposal reference, got {other:?}"),
    }

    // It holds no content, so nothing serves it and no folder gained a file.
    assert_eq!(
        read_attachment_in(&root, LogScope::Artifact, &folded, "p1").unwrap_err(),
        ERR_ATTACHMENT_NOT_FOUND,
    );
    assert!(
        !attachments_dir(dir.path()).exists()
            || std::fs::read_dir(attachments_dir(dir.path())).unwrap().next().is_none(),
        "a reference stores nothing (CMS-FR-49)",
    );

    // CMS-FR-60, CMS-FR-50: the reference is immutable, whatever becomes of what it
    // names — this module never reads the proposal and never learns of a
    // decision.
    let again = list_fragment_discussions_in(&root, "spec.md")
        .into_iter()
        .find(|t| t.id == thread.id)
        .expect("thread");
    assert_eq!(
        again.comments.last().unwrap().attachments,
        posted.attachments,
        "byte-for-byte what it was (CMS-FR-50)",
    );
}

/// CMS-FR-66, CMS-FR-42, CMS-FR-43 / CMS-FR-50 / CMS-FR-60: a `prompt_proposal` reference reaches a
/// comment through `append_as` alone, folds as an ordinary comment, holds no
/// content, and is never read, resolved, or validated (CMS-FR-66).
#[test]
fn a_prompt_proposal_reference_folds_holds_no_content_and_is_never_validated() {
    let dir = temp_root();
    let root = fsa::RootFs::for_root(dir.path());
    std::fs::write(dir.path().join("spec.md"), "hello there").unwrap();
    let thread = open_artifact_fragment_in(
        &root,
        "spec.md",
        anchor(0, 5, "hello"),
        "@arch what would you change?".into(),
        Vec::new(),
        &human("ada"),
        "2026-01-01T00:00:00Z",
    )
    .unwrap();

    append_agent_comment_with(
        &root,
        ThreadRef::artifact("spec.md"),
        &thread.id,
        "c-prompt-proposal".into(),
        "Leads with the point.".into(),
        vec![Attachment::PromptProposal {
            proposal_id: "pp1".into(),
            artifact_id: "prompts/review.md".into(),
            path: "prompts/review.md".into(),
            update: None,
        }],
        Stamp { by: &agent("a1", "arch"), at: "2026-01-01T00:01:00Z" },
    )
    .expect("appended");

    let folded = list_fragment_discussions_in(&root, "spec.md")
        .into_iter()
        .find(|t| t.id == thread.id)
        .expect("thread");
    let posted = folded.comments.last().expect("the agent's comment");
    assert_eq!(posted.id, "c-prompt-proposal");
    assert_eq!(posted.attachments.len(), 1, "and it is the only attachment");
    match &posted.attachments[0] {
        Attachment::PromptProposal { proposal_id, artifact_id, path, .. } => {
            assert_eq!(proposal_id, "pp1");
            assert_eq!(artifact_id, "prompts/review.md");
            assert_eq!(path, "prompts/review.md");
        }
        other => panic!("expected a prompt proposal reference, got {other:?}"),
    }
    // CMS-FR-42: no media type, no digest, and no bytes.
    let encoded = serde_json::to_value(&posted.attachments[0]).expect("json");
    assert_eq!(encoded["kind"], "promptProposal");
    for absent in ["mediaType", "digest", "bytes", "url", "filename"] {
        assert!(encoded.get(absent).is_none(), "it carries no {absent}");
    }

    // CMS-FR-66, CMS-FR-42, CMS-FR-43: nothing serves it, and no folder gained a file.
    assert_eq!(
        read_attachment_in(&root, LogScope::Artifact, &folded, "pp1").unwrap_err(),
        ERR_ATTACHMENT_NOT_FOUND,
    );
    assert!(
        !attachments_dir(dir.path()).exists()
            || std::fs::read_dir(attachments_dir(dir.path())).unwrap().next().is_none(),
        "a reference stores nothing (CMS-FR-49)",
    );

    // CMS-FR-66, CMS-FR-50: the artifact it names is deleted, and the fold still serves
    // the attachment rather than dropping or erroring on it.
    std::fs::remove_file(dir.path().join("spec.md")).unwrap();
    let again = list_fragment_discussions_in(&root, "spec.md")
        .into_iter()
        .find(|t| t.id == thread.id)
        .expect("thread");
    assert_eq!(
        again.comments.last().unwrap().attachments,
        posted.attachments,
        "byte-for-byte what it was (CMS-FR-50)",
    );

    // CMS-FR-66, CMS-FR-42, CMS-FR-43 / CMS-FR-60: no `AttachmentInput` variant produces one, so no
    // caller of a Tauri command can put either reference kind on a comment.
    const SOURCE: &str = include_str!("../model.rs");
    let input = SOURCE
        .split("pub enum AttachmentInput")
        .nth(1)
        .expect("the input enum")
        .split("\n}")
        .next()
        .expect("its body");
    let variants = input_variants(input);
    assert!(
        !variants.iter().any(|v| *v == "Proposal" || *v == "PromptProposal"),
        "no proposal variant: {input}"
    );
}

/// The variant names of an enum body taken from source, one per line that
/// opens a variant.
fn input_variants(body: &str) -> Vec<&str> {
    body.lines()
        .filter_map(|line| line.strip_prefix("    "))
        .filter(|line| !line.starts_with(' ') && !line.starts_with('#') && !line.starts_with('/'))
        .filter_map(|line| line.split([' ', '{', ',', '(']).next())
        .filter(|name| name.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
        .collect()
}

/// CMS-FR-37, CMS-FR-49, CMS-FR-55, CMS-FR-39: a task's whole review lives in
/// the repository machine store under the task's stable id, so filing the
/// task and moving it between folders leave it exactly where it is — and
/// deleting the task takes it.
#[test]
fn a_tasks_review_is_addressed_by_its_stable_id_and_a_move_leaves_it_there() {
    let dir = temp_root();
    let root = &crate::fs::RootFs::for_root(dir.path());
    crate::tasks::create_tasks_folder_impl(root, "", "UI").unwrap();
    crate::tasks::create_tasks_folder_impl(root, "UI", "Components").unwrap();
    crate::tasks::create_tasks_folder_impl(root, "", "backend").unwrap();
    let task =
        crate::tasks::create_task_impl(root, Some("spec"), Some("UI/Components")).unwrap().task.id;
    let file_rel = "ui/spec.md";

    // An anchored thread on one of the task's files, and a discussion about
    // the task entire, each carrying an attachment.
    append_as_scoped(
        root,
        LogScope::Task { task_id: &task },
        file_rel,
        &human("raver119"),
        "2026-02-01T00:00:00Z",
        vec![
            (
                "t1".to_string(),
                EventBody::ThreadOpened {
                    artifact_path: file_rel.into(),
                    anchor: legacy_anchor(0, 3, "abc"),
                },
            ),
            (
                "t1".to_string(),
                EventBody::CommentAdded {
                    comment_id: "c1".into(),
                    body: "tighten this".into(),
                    quotes: Vec::new(),
                    attachments: store_attachments(
                        root,
                        LogScope::Task { task_id: &task },
                        vec![inline_png("anchored.png", b"anchored-bytes")],
                    )
                    .unwrap(),
                    option_descriptions: Vec::new(),
                    spoken_original: None,
                    tool_calls: Vec::new(),
                    topic_id: None,
                    facts: Default::default(),
                },
            ),
        ],
    )
    .unwrap();
    let discussion = open_discussion_in(
        root,
        root,
        &DiscussionTarget::Task { task_id: task.clone() },
        None,
        "rework the graduation part".into(),
        vec![inline_png("shot.png", b"discussion-bytes")],
        Stamp { by: &human("raver119"), at: "2026-02-01T00:00:01Z" },
    )
    .unwrap();

    // CMS-FR-37 / CMS-FR-55: both logs are in the store, under the task's
    // stable id, and nothing was written inside the task's own folder.
    let filed = root.join(".synthesis/drafts/UI/Components").join(&task);
    let review = root.join("drafts").join(&task).join("comments");
    assert!(review.join(DISCUSSION_LOG_NAME).is_file());
    assert!(review.join(format!("{}.jsonl", log_id(file_rel))).is_file());
    assert!(!filed.join("comments").exists(), "nothing was written inside the task's own folder",);
    assert!(
        !root.join(COMMENTS_REL).join("attachments").exists(),
        "and nothing in the artifact scope's own folder",
    );

    let anchored_before = list_task_fragment_discussions_in(root, &task, file_rel);
    let discussions_before = fold_discussion(root, &task);
    assert_eq!(anchored_before.len(), 1);
    assert_eq!(discussions_before.len(), 1);

    // The move changes nothing about the review: the store is addressed by the
    // task's stable id, so the same threads and the same attachments are read
    // back at the same path.
    crate::tasks::move_task_to_folder_impl(root, &task, "backend").unwrap();

    assert_eq!(list_task_fragment_discussions_in(root, &task, file_rel), anchored_before);
    assert_eq!(fold_discussion(root, &task), discussions_before);
    assert!(!filed.exists(), "the task's own folder moved");

    let moved_comments = task_comments_dir(root, &task).unwrap();
    assert_eq!(moved_comments, review, "the review did not move with it");
    for digest in [fsa::sha256_bytes(b"anchored-bytes"), fsa::sha256_bytes(b"discussion-bytes")] {
        assert!(
            moved_comments.join(ATTACHMENTS_SUBDIR).join(&digest).is_file(),
            "the blob stayed where it was",
        );
    }
    // CMS-FR-49: each is served back on the same terms — the anchored thread's
    // blob as readily as the discussion's.
    let served = read_attachment_in(
        root,
        attachment_scope(&discussion),
        &fold_discussion(root, &task)[0],
        &fsa::sha256_bytes(b"discussion-bytes"),
    )
    .expect("the discussion's blob");
    assert_eq!(served.filename, "shot.png");
    let anchored = read_attachment_in(
        root,
        LogScope::Task { task_id: &task },
        &list_task_fragment_discussions_in(root, &task, file_rel)[0],
        &fsa::sha256_bytes(b"anchored-bytes"),
    )
    .expect("the anchored thread's blob");
    assert_eq!(anchored.filename, "anchored.png");

    // An attachment stored *after* the move lands in the same folder, the
    // task's id being what addresses it.
    store_attachments(
        root,
        LogScope::Task { task_id: &task },
        vec![inline_png("later.png", b"after-the-move")],
    )
    .unwrap();
    assert!(moved_comments
        .join(ATTACHMENTS_SUBDIR)
        .join(fsa::sha256_bytes(b"after-the-move"))
        .is_file());
    assert!(
        !root.join(".synthesis/drafts/backend").join(&task).join("comments").exists(),
        "and still nothing inside the task's own folder",
    );

    // CMS-FR-39: deleting the task takes the whole review with it.
    crate::tasks::delete_task_impl(root, root, &task).unwrap();
    assert!(list_task_fragment_discussions_in(root, &task, file_rel).is_empty());
    assert!(fold_discussion(root, &task).is_empty());
    assert!(
        !root.join(".synthesis/drafts/backend").join(&task).exists(),
        "nothing anywhere under the tasks root names that task",
    );
    assert!(!review.exists(), "and the store holds nothing for it either (CMS-FR-39)",);
}

/// CMS-FR-61, CMS-FR-30, CMS-FR-40, CMS-FR-25, CMS-FR-52: one thread by its id alone, whatever kind and whichever scope
/// — and nothing written or announced by asking.
#[test]
fn a_thread_is_read_by_its_id_alone_in_either_scope() {
    let dir = temp_root();
    let root = &crate::fs::RootFs::for_root(dir.path());
    root.write_text_atomic(root.join("onboarding.md"), "the first session\n").unwrap();

    let anchored = open(
        root,
        "onboarding.md",
        anchor(0, 17, "the first session"),
        "which session?",
        "2026-02-01T00:00:00Z",
    );
    let artifact_discussion = open_artifact_discussion(
        root,
        "onboarding.md",
        "about the whole file",
        "2026-02-01T00:01:00Z",
    );
    let task = make_task(root, "artifact-window");
    let task_discussion =
        open_discussion(root, &task, "about the whole task", "2026-02-01T00:02:00Z");

    // A task-scoped **anchored** thread, which is the fourth combination and
    // reaches `read_discussion_by_id` through its own branch.
    append_as_scoped(
        root,
        LogScope::Task { task_id: &task },
        "ui/spec.md",
        &human("raver119"),
        "2026-02-01T00:03:00Z",
        vec![
            (
                "t-task-anchored".to_string(),
                EventBody::ThreadOpened {
                    artifact_path: "ui/spec.md".into(),
                    anchor: legacy_anchor(0, 3, "abc"),
                },
            ),
            (
                "t-task-anchored".to_string(),
                EventBody::CommentAdded {
                    comment_id: "c-task-anchored".into(),
                    body: "about this passage of the task".into(),
                    quotes: Vec::new(),
                    attachments: Vec::new(),
                    option_descriptions: Vec::new(),
                    spoken_original: None,
                    tool_calls: Vec::new(),
                    topic_id: None,
                    facts: Default::default(),
                },
            ),
        ],
    )
    .unwrap();
    let task_anchored = list_task_fragment_discussions_in(root, &task, "ui/spec.md")
        .into_iter()
        .next()
        .expect("the task's anchored thread");

    for expected in [&anchored, &artifact_discussion, &task_discussion, &task_anchored] {
        let found = read_discussion_by_id(root, root, &expected.id)
            .unwrap_or_else(|| panic!("thread {} is readable by id", expected.id));
        assert_eq!(found.id, expected.id);
        assert_eq!(found.target, expected.target);
        assert_eq!(found.fragment_target, expected.fragment_target);
        assert_eq!(
            found.comments.iter().map(|c| c.body.clone()).collect::<Vec<_>>(),
            expected.comments.iter().map(|c| c.body.clone()).collect::<Vec<_>>(),
        );
    }
    // CMS-FR-40: the project-wide list carries both task-owned discussions,
    // each under its task target.
    let all = list_all_discussions_in(root, root);
    for expected in [&task_discussion, &task_anchored] {
        let listed = all
            .iter()
            .find(|i| i.discussion.id == expected.id)
            .unwrap_or_else(|| panic!("{} is in the project-wide list", expected.id));
        assert_eq!(listed.discussion.target, expected.target);
    }

    // CMS-FR-30: an id no log holds.
    assert!(read_discussion_by_id(root, root, "no-such-thread").is_none());

    // CMS-FR-25: the log outlives the artifact it was written about.
    let before = std::fs::read_to_string(log_path(root, "onboarding.md").unwrap()).unwrap();
    std::fs::remove_file(root.join("onboarding.md")).unwrap();
    assert_eq!(
        read_discussion_by_id(root, root, &anchored.id).map(|t| t.id),
        Some(anchored.id.clone()),
    );

    // CMS-FR-52: reading appends nothing anywhere — the task's own logs
    // included, which one artifact log being byte-identical would not show.
    assert_eq!(std::fs::read_to_string(log_path(root, "onboarding.md").unwrap()).unwrap(), before,);
    assert_eq!(
        discussion_log_lines(root, &task).len(),
        2,
        "the task's discussion log is exactly the two lines that opened it",
    );
    assert_eq!(
        list_task_fragment_discussions_in(root, &task, "ui/spec.md").len(),
        1,
        "and its per-file log still holds exactly the one thread",
    );
}

// CMS-FR-BSQB: a recording's reference carries no `update`, and an update's
// reference round-trips its counts.
#[test]
fn an_update_reference_round_trips_its_counts_and_a_recording_carries_none() {
    let recorded = Attachment::Proposal {
        proposal_id: "p1".into(),
        task_id: "d1".into(),
        path: "ui/spec.md".into(),
        update: None,
    };
    let json = serde_json::to_value(&recorded).expect("json");
    assert!(json.get("update").is_none(), "absent on a recording: {json}");
    let updated = Attachment::PromptProposal {
        proposal_id: "pp1".into(),
        artifact_id: "prompts/review.md".into(),
        path: "prompts/review.md".into(),
        update: Some(crate::comments::ProposalUpdateCounts { changed: 1, added: 2, withdrawn: 3 }),
    };
    let json = serde_json::to_value(&updated).expect("json");
    assert_eq!(json["update"], serde_json::json!({ "changed": 1, "added": 2, "withdrawn": 3 }));
    assert_eq!(serde_json::from_value::<Attachment>(json).expect("parse"), updated);
}
