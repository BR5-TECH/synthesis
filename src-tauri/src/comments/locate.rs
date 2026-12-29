//! The agent write path, and finding a thread by its id alone.

use super::*;

/// CMS-FR-41: the agent write path — the *only* way a comment is attributed to
/// an agent, and reachable from no Tauri command.
///
/// It goes through [`append_as`]'s machinery rather than beside it, so an agent
/// is subject to every rule an author is: a resolved thread refuses it with the
/// same `discussion_resolved` error and gains no line (CMS-FR-17), and the appended
/// line is the same `comment_added` event with the same fields. A thread's log
/// therefore carries no evidence of who or what appended it beyond the
/// participant already stamped in `by`.
///
pub fn append_agent_comment(
    root: &crate::fs::RootFs,
    scope: LogScope<'_>,
    file_rel: &str,
    thread_id: &str,
    body: String,
    by: &Participant,
    at: &str,
) -> Result<Discussion, String> {
    append_agent_comment_to(root, ThreadRef { scope, file_rel }, thread_id, body, by, at)
}

/// [`append_agent_comment`] naming the conversation as a [`ThreadRef`], which is
/// what lets an agent answer a discussion on exactly the terms it answers an
/// anchored thread (CMS-FR-54).
pub fn append_agent_comment_to(
    root: &crate::fs::RootFs,
    target: ThreadRef<'_>,
    thread_id: &str,
    body: String,
    by: &Participant,
    at: &str,
) -> Result<Discussion, String> {
    // AGC-FR-17: an agent contributes prose and never a file, so every `url` and
    // every `blob` a thread holds was put there by the participant who attached
    // it. The one exception is a proposal reference, which goes through the
    // sibling below rather than through here.
    append_agent_comment_with(
        root,
        target,
        thread_id,
        new_note_id(),
        body,
        Vec::new(),
        Stamp { by, at },
    )
}

/// [`append_agent_comment_to`] carrying attachments, under a comment id the
/// caller chose.
///
/// The only caller is `crate::task_proposals` (DCP-FR-05), and it needs both
/// halves. The `proposal` attachment is what a surface renders its accept control
/// from (CMS-FR-60); and the **id is supplied rather than returned** because
/// DCP-FR-06 requires the proposal's record to reach disk *before* this comment
/// is appended, and a record has to name the comment it will be announced by. An
/// id minted here would force the record to be written after the append, which is
/// the one ordering that can leave a conversation announcing a proposal that was
/// never recorded.
///
/// Deliberately not a Tauri command and not reachable from the frontend — see
/// [`AttachmentInput`], which has no variant that could produce a proposal
/// reference.
///
/// Attachments here are already-stored [`Attachment`] values rather than inputs,
/// because a `proposal` has no content to store: `store_attachment` is the path
/// bytes take to disk, and this reference has none.
pub fn append_agent_comment_with(
    root: &crate::fs::RootFs,
    target: ThreadRef<'_>,
    thread_id: &str,
    comment_id: String,
    body: String,
    attachments: Vec<Attachment>,
    stamp: Stamp<'_>,
) -> Result<Discussion, String> {
    append_agent_answer_with(
        root,
        target,
        thread_id,
        comment_id,
        // AGC-FR-YBJC: a comment that a tool of a running turn appends carries
        // the tool list of that turn so far.
        AnswerContent {
            tool_calls: turn_marks::turn_tool_list(thread_id, stamp.by),
            body,
            attachments,
        },
        stamp,
    )
}

/// What a delivered agent answer holds besides its author: the body, the
/// attachments of an agent group, and the tool list of the turn (CMS-FR-HRDN).
pub struct AnswerContent {
    pub body: String,
    pub attachments: Vec<Attachment>,
    pub tool_calls: Vec<SavedToolCall>,
}

/// [`append_agent_comment_with`] carrying the tool list of the turn that
/// delivered the answer. All fields of the comment go in one append, so the
/// tool list is never written later and never changed (CMS-FR-04, CMS-FR-HRDN).
pub fn append_agent_answer_with(
    root: &crate::fs::RootFs,
    target: ThreadRef<'_>,
    thread_id: &str,
    comment_id: String,
    content: AnswerContent,
    stamp: Stamp<'_>,
) -> Result<Discussion, String> {
    let Stamp { by, at } = stamp;
    let AnswerContent { body, attachments, tool_calls } = content;
    let tool_calls = clip_key_inputs(tool_calls);
    // TPL-FR-EUOU: the tag of the body, else the one of the reply that this
    // comment comes from.
    let taken = take_topic_tag(&body);
    let read = match taken.read {
        TopicRead::None => turn_marks::take_turn_topic(thread_id, by),
        read => read,
    };
    if taken.body.trim().is_empty() && !body.trim().is_empty() {
        return Err(ERR_EMPTY_BODY.to_string());
    }
    // CMS-FR-LHGM: 1 to 3 cards.
    let cards = |a: &Attachment| match a {
        Attachment::DecisionCards { items } => (1..=MAX_DECISION_CARDS).contains(&items.len()),
        _ => true,
    };
    if !attachments.iter().all(cards) {
        return Err(ERR_MALFORMED_ATTACHMENT.to_string());
    }
    // AGC-FR-VDOO: the group marks of the agent's running turn.
    let mut attachments = turn_marks::with_turn_marks(thread_id, by, attachments);
    let thread = target.find(root, thread_id)?;
    // CMS-FR-17 / CMS-FR-41: a resolution stops an agent exactly as it stops a
    // person.
    if thread.resolved {
        return Err(ERR_DISCUSSION_RESOLVED.to_string());
    }
    let labelled = crate::conversation::labels::Labelled {
        discussion: &thread,
        comment_id: &comment_id.clone(),
        by,
        at,
    };
    let facts = turn_marks::answer_facts(thread_id, by, &read);
    // DRT-FR-FHKP.
    attachments.extend(turn_marks::take_turn_cards(thread_id, by));
    crate::conversation::labels::with_label(root, labelled, read, |topic_id| {
        append_as_scoped(
            root,
            target.scope,
            target.file_rel,
            by,
            at,
            vec![(
                thread_id.to_string(),
                EventBody::CommentAdded {
                    comment_id,
                    body: taken.body,
                    quotes: Vec::new(),
                    attachments,
                    option_descriptions: Vec::new(),
                    spoken_original: None,
                    tool_calls,
                    topic_id,
                    facts,
                },
            )],
        )
    })?;
    target.find(root, thread_id)
}

/// CMS-FR-HRDN: a key input is plain text of at most [`SAVED_KEY_INPUT_LIMIT`]
/// characters, whatever the caller supplied.
pub(super) fn clip_key_inputs(mut calls: Vec<SavedToolCall>) -> Vec<SavedToolCall> {
    for call in &mut calls {
        if let Some(input) = call.key_input.as_mut() {
            if input.chars().count() > SAVED_KEY_INPUT_LIMIT {
                *input = input.chars().take(SAVED_KEY_INPUT_LIMIT).collect();
            }
        }
    }
    calls
}

/// One discussion of a known owner, by id.
///
/// The fast form of [`read_discussion_by_id`] for a caller that holds the owner as
/// well as the id, so only that owner's logs are read.
pub fn locate_discussion_of(
    root: &crate::fs::RootFs,
    target: &DiscussionTarget,
    discussion_id: &str,
) -> Option<Discussion> {
    list_discussions_in(root, target).into_iter().find(|d| d.id == discussion_id)
}

/// One note discussion by id alone, for a caller that holds a conversation's
/// identity and not the note it belongs to — `read_discussion` serving a surface
/// that no longer holds the owner (CMS-FR-61).
///
/// A walk of the notes comments root rather than a derivation, because the id
/// this is given is the *discussion's* and the folders are keyed by the note's.
pub fn locate_note_discussion(root: &crate::fs::RootFs, discussion_id: &str) -> Option<Discussion> {
    let dir = fsa::resolve_under(root, format!("{COMMENTS_REL}/{NOTES_SUBDIR}")).ok()?;
    let entries = root.list_dir(&dir).ok()?;
    entries
        .into_iter()
        .filter(|entry| !entry.name.starts_with(DISCARDED_PREFIX))
        .filter_map(|entry| note_discussion_of(root, &entry.name))
        .find(|d| d.id == discussion_id)
}

/// CMS-FR-61: the one discussion an id names, whatever its owner and whether or
/// not it has a fragment.
///
/// The only read keyed by a **discussion** rather than by the owner it belongs
/// to. The artifact scope goes first, being one directory listing where almost
/// every discussion lives; then the notes, which cost one directory listing; then
/// each task's own storage, which costs a tasks scan.
pub fn read_discussion_by_id(
    root: &crate::fs::RootFs,
    worktree: &crate::fs::RootFs,
    discussion_id: &str,
) -> Option<Discussion> {
    if let Some(item) = list_all_artifact_discussions_in(root, worktree)
        .into_iter()
        .find(|item| item.discussion.id == discussion_id)
    {
        return Some(item.discussion);
    }
    if let Some(discussion) = locate_note_discussion(root, discussion_id) {
        return Some(discussion);
    }
    // CMS-FR-GWBK: a Map thread is found by its id in the log of the Map owner.
    // CMS-FR-JPJR: and one of the project itself in the log of that owner.
    let mut whole_project =
        fold_map_discussions(root).into_iter().chain(fold_project_discussions(root));
    if let Some(discussion) = whole_project.find(|d| d.id == discussion_id) {
        return Some(discussion);
    }
    // FDS-FR-GVRK: a Factory thread is found by its id in the log of its target.
    for target in stored_factory_targets(root) {
        if let Some(discussion) = locate_discussion_of(root, &target, discussion_id) {
            return Some(discussion);
        }
    }
    for task in crate::tasks::list_tasks_impl(worktree).tasks {
        let target = DiscussionTarget::Task { task_id: task.id };
        if let Some(discussion) = locate_discussion_of(root, &target, discussion_id) {
            return Some(discussion);
        }
    }
    // CMS-FR-GJEY: last, the change owners, each a small folder of the store.
    for (stream_id, change) in stored_change_owners(root) {
        let target = DiscussionTarget::Change { stream_id, change };
        if let Some(discussion) = locate_discussion_of(root, &target, discussion_id) {
            return Some(discussion);
        }
    }
    // CMS-FR-RJWN: the document owners, each a small folder of the store.
    locate_document_discussion(root, discussion_id)
}

/// The note a discussion id belongs to, for a caller that has to reach the note
/// behind a conversation — the builder assembling a turn's `note_context`
/// (AGC-FR-07).
pub fn note_of_discussion(root: &crate::fs::RootFs, discussion_id: &str) -> Option<String> {
    locate_note_discussion(root, discussion_id).and_then(|d| d.note_id().map(str::to_string))
}
