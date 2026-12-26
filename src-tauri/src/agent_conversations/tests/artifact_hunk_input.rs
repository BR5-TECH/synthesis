//! A `proposal_hunk` attachment naming a hunk of a prompt change proposal, in
//! the input a turn carries (AGC-FR-DKHT, CMS-FR-AHDQ).
//!
//! One part of `../tests/mod.rs`, which holds the harness these all run
//! against and the rule they are all written under.

use super::*;

const PROMPT_PATH: &str = "prompts/review.md";
const PROMPT_BODY: &str = "# Review\n\nRead the file, summarise it and file a note.\n";

/// A prompt artifact with a discussion on it, typed by a file-scope assignment.
fn seed_prompt(h: &Harness) -> Discussion {
    let root = h.root();
    std::fs::create_dir_all(root.path().join("prompts")).expect("dirs");
    std::fs::write(root.path().join(PROMPT_PATH), PROMPT_BODY).expect("prompt");
    std::fs::create_dir_all(root.path().join(".synthesis")).expect("dirs");
    std::fs::write(
        root.path().join(".synthesis/library.toml"),
        format!("[assignments.\"{PROMPT_PATH}\"]\ntype = \"prompt\"\nscope = \"file\"\n"),
    )
    .expect("assignment");
    crate::comments::open_discussion_in(
        &root,
        &root,
        &crate::comments::DiscussionTarget::Artifact { artifact_id: PROMPT_PATH.into() },
        None,
        "@arch what would you change?".into(),
        Vec::new(),
        crate::comments::Stamp { by: &human("ada"), at: "2099-01-01T00:00:00Z" },
    )
    .expect("discussion")
}

/// One replacement recorded against the prompt and left standing.
fn record_one(h: &Harness, thread_id: &str) -> crate::prompt_proposals::PromptChangeProposal {
    let hunks = [crate::text_hunks::hunks::ProposedHunk::from_fields(
        Some("file a note".into()),
        Some("file two notes".into()),
        None,
        None,
        None,
        None,
    )];
    crate::prompt_proposals::record_prompt_proposal(
        &h.app.handle().clone(),
        &h.root(),
        &h.root(),
        crate::prompt_proposals::NewPromptProposal {
            artifact_id: PROMPT_PATH,
            change: crate::prompt_proposals::ProposedChange::Hunks(&hunks),
            rationale: "Two notes are clearer.",
            agent: &crate::comments::Participant::Agent {
                agent_id: "a1".into(),
                handle: "arch".into(),
                model: None,
                title: None,
            },
            thread_id,
        },
    )
    .expect("recorded")
}

/// CMS-FR-AHDQ: a hunk discussion of the artifact — a new discussion record
/// whose opening comment carries one `proposal_hunk` naming the artifact.
fn open_hunk_discussion(h: &Harness, proposal_id: &str, hunk_id: &str) -> Discussion {
    open_step_discussion(h, proposal_id, hunk_id, None)
}

/// [`open_hunk_discussion`] about one step of the hunk (CMS-FR-HCKM).
fn open_step_discussion(
    h: &Harness,
    proposal_id: &str,
    hunk_id: &str,
    step: Option<crate::comments::HunkStep>,
) -> Discussion {
    crate::comments::open_discussion_in(
        &h.root(),
        &h.root(),
        &crate::comments::DiscussionTarget::Artifact { artifact_id: PROMPT_PATH.into() },
        None,
        "@arch why two?".into(),
        vec![crate::comments::AttachmentInput::ProposalHunk {
            change: None,
            proposal_id: proposal_id.into(),
            hunk_id: hunk_id.into(),
            draft_id: None,
            artifact_id: Some(PROMPT_PATH.into()),
            path: PROMPT_PATH.into(),
            step,
        }],
        crate::comments::Stamp { by: &human("ada"), at: "2099-01-02T00:00:00Z" },
    )
    .expect("hunk discussion")
}

// AGC-FR-DKHT / CMS-FR-AHDQ: a hunk discussion's opening comment names its
// hunk in the turn's input — id, kind, state, and bounded excerpts — read from
// the prompt proposal store, exactly as a draft's does.
#[test]
fn an_artifact_proposal_hunk_names_its_change_on_the_current_comment() {
    let h = Harness::new(vec![]);
    let thread = seed_prompt(&h);
    let proposal = record_one(&h, &thread.id);
    let hunk_id = proposal.ledger[0].id.clone();
    let discussion = open_hunk_discussion(&h, &proposal.id, &hunk_id);
    let trigger = discussion.comments[0].id.clone();

    let sections =
        build_input(Roots::same(&h.root()), &ConversationOrigin::of(&discussion), &trigger);
    let expected = format!(
        "[about proposed edit {hunk_id} to {PROMPT_PATH}: replace — undecided — changes: \"file a note\" — offers: \"file two notes\"]"
    );
    let current = section_of(&sections, TAG_CURRENT_COMMENT);
    assert!(current.body.contains(&expected), "{}", current.body);

    // AGC-FR-WWPC: the same line with the step that the comment names.
    let step = crate::comments::HunkStep { id: "n4".into(), label: "Check the limit".into() };
    let discussion = open_step_discussion(&h, &proposal.id, &hunk_id, Some(step));
    let trigger = discussion.comments[0].id.clone();
    let sections =
        build_input(Roots::same(&h.root()), &ConversationOrigin::of(&discussion), &trigger);
    let expected = format!(
        "{} — about its step n4: \"Check the limit\"]",
        expected.strip_suffix(']').unwrap()
    );
    let current = section_of(&sections, TAG_CURRENT_COMMENT);
    assert!(current.body.contains(&expected), "{}", current.body);
}

// AGC-FR-KSWV, CMS-FR-MAIF, CMS-FR-LHGM: the state of the Dashboard conversation
// holds the open proposal of a file that one of its comments carries. A comment of the author there is about one of its edits.
#[test]
fn the_dashboard_conversation_holds_the_open_proposals_of_its_comments() {
    let h = Harness::new(vec![]);
    let root = h.root();
    let thread = seed_prompt(&h);
    let proposal = record_one(&h, &thread.id);
    let hunk_id = proposal.ledger[0].id.clone();
    let opening = |body: &str, attachments| crate::comments::Opening {
        body: body.into(),
        attachments,
        spoken_original: None,
    };
    let target = DiscussionTarget::floor();
    let author = human("ada");
    let stamp = |at| crate::comments::Stamp { by: &author, at };
    let (floor, _) = crate::comments::open_factory_thread_in(
        &root,
        &target,
        opening("Fix the prompt.", Vec::new()),
        None,
        stamp("2099-01-01T00:00:00Z"),
    )
    .unwrap();
    let agent = crate::comments::Participant::Agent {
        agent_id: "a1".into(),
        handle: "arch".into(),
        model: None,
        title: None,
    };
    let carried = crate::comments::Attachment::PromptProposal {
        proposal_id: proposal.id.clone(),
        artifact_id: PROMPT_PATH.into(),
        path: PROMPT_PATH.into(),
        update: None,
    };
    let card = crate::comments::DecisionCardItem { inbox_id: "i1".into(), title: "Go?".into() };
    let cards = crate::comments::Attachment::DecisionCards { items: vec![card] };
    crate::comments::append_agent_comment_with(
        &root,
        floor.log_ref(),
        &floor.id,
        "c1".into(),
        "Two notes.".into(),
        vec![carried, cards],
        crate::comments::Stamp { by: &agent, at: "2099-01-01T00:00:01Z" },
    )
    .unwrap();
    let about = crate::comments::AttachmentInput::ProposalHunk {
        change: None,
        proposal_id: proposal.id.clone(),
        hunk_id: hunk_id.clone(),
        draft_id: None,
        artifact_id: Some(PROMPT_PATH.into()),
        path: PROMPT_PATH.into(),
        step: None,
    };
    // FDS-FR-ZIGT: the comment goes into the one conversation.
    let (floor, trigger) = crate::comments::open_factory_thread_in(
        &root,
        &target,
        opening("Why two?", vec![about]),
        None,
        stamp("2099-01-01T00:00:02Z"),
    )
    .unwrap();
    assert_eq!(floor.comments.len(), 3);
    let input = || build_input(Roots::same(&root), &ConversationOrigin::of(&floor), &trigger);
    let sections = input();
    let state = &section_of(&sections, TAG_DISCUSSION_STATE).body;
    assert!(state.contains(&format!("The open proposal to {PROMPT_PATH}")), "{state}");
    assert!(state.contains(&format!("place 1 — id {hunk_id} — pending")), "{state}");
    let current = &section_of(&sections, TAG_CURRENT_COMMENT).body;
    assert!(current.contains(&format!("[about proposed edit {hunk_id} to")), "{current}");
    let history = &section_of(&sections, TAG_DISCUSSION_HISTORY).body;
    assert!(history.contains("the decision cards: \"Go?\" (inbox item i1)"), "{history}");
}

// AGC-FR-DKHT: the state named is the hunk's state as it stands now.
#[test]
fn an_artifact_proposal_hunk_names_the_state_its_hunk_holds_now() {
    let h = Harness::new(vec![]);
    let thread = seed_prompt(&h);
    let proposal = record_one(&h, &thread.id);
    let hunk_id = proposal.ledger[0].id.clone();
    crate::prompt_proposals::hold_hunk_impl(&h.root(), &proposal.id, &hunk_id, true).expect("held");
    let discussion = open_hunk_discussion(&h, &proposal.id, &hunk_id);
    let trigger = discussion.comments[0].id.clone();
    let sections =
        build_input(Roots::same(&h.root()), &ConversationOrigin::of(&discussion), &trigger);
    let current = section_of(&sections, TAG_CURRENT_COMMENT);
    assert!(
        current
            .body
            .contains(&format!("proposed edit {hunk_id} to {PROMPT_PATH}: replace — undecided")),
        "{}",
        current.body
    );
}

// AGC-FR-DKHT: a reference that cannot be read degrades to the bare line that
// names it, so the agent can still pass its id in an update.
#[test]
fn an_artifact_proposal_hunk_that_cannot_be_read_keeps_a_bare_line() {
    let h = Harness::new(vec![]);
    seed_prompt(&h);
    let discussion = open_hunk_discussion(&h, "p-nonesuch", "h-nonesuch");
    let trigger = discussion.comments[0].id.clone();
    let sections =
        build_input(Roots::same(&h.root()), &ConversationOrigin::of(&discussion), &trigger);
    let current = section_of(&sections, TAG_CURRENT_COMMENT);
    assert!(
        current.body.contains(&format!("[about proposed edit h-nonesuch to {PROMPT_PATH}]")),
        "{}",
        current.body
    );
}

// AGC-FR-CGCI / AGC-FR-RVQP / AGC-FR-RENU: the proposal's own
// `prompt_proposal` reference renders its changes with their ids and states in
// the history of the conversation it was posted into, and an update's reference
// renders the counts of what it did.
#[test]
fn a_prompt_proposal_reference_renders_its_changes_and_an_update_its_counts() {
    let h = Harness::new(vec![]);
    let thread = seed_prompt(&h);
    let proposal = record_one(&h, &thread.id);
    let hunk_id = proposal.ledger[0].id.clone();
    crate::prompt_proposals::update_prompt_proposal(
        &h.app.handle().clone(),
        &h.root(),
        &h.root(),
        crate::prompt_proposals::PromptProposalUpdate {
            artifact_id: PROMPT_PATH,
            updates: &[crate::text_hunks::updates::UpdateEntry::Withdraw {
                id: hunk_id.clone(),
                diagram: false,
            }],
            rationale: "Not needed. <spoken>Withdrawn.</spoken>",
            agent: &crate::comments::Participant::Agent {
                agent_id: "a1".into(),
                handle: "arch".into(),
                model: None,
                title: None,
            },
            thread_id: &thread.id,
        },
    )
    .expect("updated");
    let thread = crate::comments::add_comment_to(
        &h.root(),
        crate::comments::ThreadRef::artifact_discussion(PROMPT_PATH),
        &thread.id,
        "@arch why?".into(),
        Vec::new(),
        Vec::new(),
        crate::comments::Stamp { by: &human("ada"), at: "2099-01-03T00:00:00Z" },
    )
    .expect("reply");
    let trigger = thread.comments.last().expect("a comment").id.clone();
    let sections = build_input(Roots::same(&h.root()), &ConversationOrigin::of(&thread), &trigger);
    let history = section_of(&sections, TAG_DISCUSSION_HISTORY);
    assert!(
        history
            .body
            .contains(&format!("1. replace — withdrawn — changed: \"file a note\" — id {hunk_id}")),
        "{}",
        history.body
    );
    assert!(!history.body.contains("offered: \"file two notes\""), "{}", history.body);
    assert!(history.body.contains("1 withdrawn]"), "{}", history.body);
    assert!(
        history.body.contains(&format!(
            "[updated the proposed edits to {PROMPT_PATH}: 0 changed, 0 added, 1 withdrawn]"
        )),
        "{}",
        history.body
    );
}
