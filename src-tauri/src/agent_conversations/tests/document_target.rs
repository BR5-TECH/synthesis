//! A turn on a document of the Documents collection (AGC-FR-05, AGC-FR-PEXY,
//! AGC-FR-QKUE, AGC-FR-DWOM, AGC-FR-QCVC, CVL-FR-QKLY, CVL-FR-06, CVL-FR-EAIL).
//!
//! The documents a builder reads are one list for the whole process, so each
//! test serves its own document ids and clears none.

use super::*;

const NAME: &str = "vendor-manual.md";
const TEXT: &str = "# Manual\n\nThe device restarts when the button is held.\n";

/// The document id that test number `n` owns.
fn doc(n: u32) -> String {
    format!("doc-{n:032x}")
}

fn target(id: &str) -> DiscussionTarget {
    DiscussionTarget::Document { document_id: id.into() }
}

fn fragment(id: &str, start: usize, end: usize) -> FragmentTarget {
    FragmentTarget { owner: target(id), path: id.into(), start, end, quote: "x".into() }
}

/// The document as the collection would serve it to the turn builders.
fn serve(id: &str, text: &str) {
    crate::documents::set_test_document(
        id,
        Ok(crate::documents::ReferenceText { name: NAME.into(), text: text.into() }),
    );
}

fn open(h: &Harness, id: &str, fragment: Option<FragmentTarget>) -> Discussion {
    crate::comments::open_discussion_unchecked(
        &h.root(),
        &target(id),
        fragment,
        "@arch what does this mean?".into(),
        Vec::new(),
        &Participant::Human { login: "raver119".into(), display_name: None, email: None },
        "2026-01-01T00:00:00Z",
    )
    .expect("discussion")
}

fn built(h: &Harness, thread: &Discussion, budget: &DocumentBudget) -> BuiltInput {
    build_input_within(
        Roots::same(&h.root()),
        &ConversationOrigin::of(thread),
        &thread.comments[0].id,
        budget,
    )
}

fn attr(section: &InputSection, key: &str) -> Option<String> {
    section.attributes.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

fn first_request(h: &Harness, thread: &Discussion) -> AgentRequest {
    h.mount();
    h.create_agent("arch", "");
    let turn = h
        .dispatch("arch", ConversationOrigin::of(thread), &thread.comments[0].id)
        .expect("dispatch");
    let settled = wait_for_terminal(h, &turn.id);
    assert_eq!(settled.state, AgentTurnState::Delivered, "{settled:?}");
    h.seam.requests().into_iter().next().expect("one request").0
}

/// A text of `lines` numbered lines, each 20 characters long.
fn long_text(lines: usize) -> String {
    (0..lines).map(|i| format!("line {i:04} of manual\n")).collect()
}

/// The tags of a document turn, as strings.
fn document_tags() -> Vec<String> {
    DOCUMENT_INPUT_TAGS.map(str::to_string).to_vec()
}

/// A budget whose `reference_document` bound is 400 characters.
const SMALL: DocumentBudget = DocumentBudget { window: 1_000, percent: 10, history_percent: 20 };

// AGC-FR-05 / AGC-FR-PEXY: the `document` builder fills `reference_document`
// with the whole text, the file name, and the id, and never the path; the input
// carries the document tags in order.
#[test]
fn the_document_builder_holds_the_whole_document() {
    let id = doc(1);
    let h = Harness::new(vec![]);
    serve(&id, TEXT);
    let thread = open(&h, &id, None);
    let input = built(&h, &thread, &DocumentBudget::default_window());
    let material = &input.sections[0];
    assert_eq!(material.tag, TAG_REFERENCE_DOCUMENT);
    assert_eq!(material.attributes.len(), 2, "{:?}", material.attributes);
    assert_eq!(attr(material, "document").as_deref(), Some(NAME));
    assert_eq!(attr(material, "id").as_deref(), Some(id.as_str()));
    assert_eq!(attr(material, "path"), None);
    assert_eq!(material.body, TEXT);
    assert!(!material.truncated);
    assert_eq!(input.document.map(|d| d.characters), Some(TEXT.chars().count() as u64));
    assert_eq!(tags_of(&input.sections), document_tags());
}

// AGC-FR-PEXY / AGC-FR-BORR: with a fragment, a document above the bound gives
// the passage around the fragment, marked truncated; the fragment opens the
// history.
#[test]
fn a_fragment_of_a_large_document_gives_the_passage_around_it() {
    let id = doc(2);
    let h = Harness::new(vec![]);
    let text = long_text(100);
    serve(&id, &text);
    let at = text.find("line 0050").expect("line 50");
    let thread = open(&h, &id, Some(fragment(&id, at, at + 9)));
    assert!(text.chars().count() > SMALL.bound_chars());
    let input = built(&h, &thread, &SMALL);
    let material = &input.sections[0];
    assert_eq!(material.tag, TAG_REFERENCE_DOCUMENT);
    assert!(material.truncated);
    assert_eq!(attr(material, "truncated").as_deref(), Some("true"));
    assert_eq!(attr(material, "lines").as_deref(), Some("100"));
    assert!(material.body.contains("line 0050 of manual"));
    assert!(!material.body.contains("line 0000 of manual"));
    assert!(material.body.chars().count() < text.chars().count());
    assert_eq!(input.sections[1].tag, TAG_DISCUSSION_HISTORY);
    assert_eq!(tags_of(&input.sections), document_tags());
}

// AGC-FR-PEXY / CMS-FR-84: fragment offsets are UTF-16 code units of the
// document text, as the frontend holds it. A fragment after text with
// characters outside the Basic Multilingual Plane (an emoji) and with accented
// letters gives the passage that holds its quote.
#[test]
fn a_fragment_after_multibyte_text_gives_the_passage_with_its_quote() {
    let id = doc(3);
    let h = Harness::new(vec![]);
    let mut text = String::new();
    for _ in 0..60 {
        text.push_str("😀😀😀😀😀😀😀😀😀é\n");
    }
    text.push_str("the TARGET passage\n");
    text.push_str(&long_text(100));
    serve(&id, &text);
    let quote = "TARGET";
    let byte = text.find(quote).expect("the quote");
    let start = text[..byte].encode_utf16().count();
    let end = start + quote.encode_utf16().count();
    assert_ne!(start, text[..byte].chars().count(), "the two offsets differ here");
    let thread = open(
        &h,
        &id,
        Some(FragmentTarget {
            owner: target(&id),
            path: id.clone(),
            start,
            end,
            quote: quote.into(),
        }),
    );
    let material = built(&h, &thread, &SMALL).sections.remove(0);
    assert!(material.truncated);
    assert!(material.body.contains("the TARGET passage"), "{}", material.body);
}

// AGC-FR-PEXY: the conversion from UTF-16 code units to characters.
#[test]
fn utf16_offsets_become_character_offsets() {
    let text = "aé😀b";
    assert_eq!(char_offset_of_utf16(text, 0), 0);
    assert_eq!(char_offset_of_utf16(text, 1), 1);
    assert_eq!(char_offset_of_utf16(text, 2), 2);
    assert_eq!(char_offset_of_utf16(text, 4), 3, "after the emoji's two units");
    assert_eq!(char_offset_of_utf16(text, 3), 2, "inside the emoji is the emoji");
    assert_eq!(char_offset_of_utf16(text, 5), 4);
    assert_eq!(char_offset_of_utf16(text, 99), 4);
}

// AGC-FR-PEXY / AGC-FR-VAIY: a whole-document discussion of a document above
// the bound gives its size and no text; at the bound it is whole.
#[test]
fn a_whole_discussion_of_a_large_document_gives_its_size_alone() {
    let id = doc(4);
    let h = Harness::new(vec![]);
    let text = long_text(100);
    serve(&id, &text);
    let thread = open(&h, &id, None);
    let input = built(&h, &thread, &SMALL);
    let material = &input.sections[0];
    assert_eq!(material.tag, TAG_REFERENCE_DOCUMENT);
    assert!(material.truncated);
    assert_eq!(material.body, metadata_line(&DocumentSize::of(&text)));
    assert_eq!(attr(material, "characters").as_deref(), Some("2000"));
    assert_eq!(input.document.map(|d| d.characters), Some(2000));

    let fits = long_text(SMALL.bound_chars() / 20);
    assert_eq!(fits.chars().count(), SMALL.bound_chars());
    serve(&id, &fits);
    let material = built(&h, &thread, &SMALL).sections.remove(0);
    assert!(!material.truncated);
    assert_eq!(material.body, fits);
}

// AGC-FR-QKUE: a document that is not in the collection, unavailable, or not
// readable gives a section that names the id, says it could not be read, and
// holds no text. The rest of the input is still there, with a fragment too.
#[test]
fn a_document_that_cannot_be_read_is_named_with_no_text() {
    let h = Harness::new(vec![]);
    let refusals = [
        None,
        Some(crate::documents::DocumentsError::UnknownDocument),
        Some(crate::documents::DocumentsError::Unavailable),
        Some(crate::documents::DocumentsError::NoText),
    ];
    for (n, refusal) in (10u32..).zip(refusals) {
        let id = doc(n);
        if let Some(error) = refusal {
            crate::documents::set_test_document(&id, Err(error));
        }
        for fragment in [None, Some(fragment(&id, 0, 4))] {
            let thread = open(&h, &id, fragment);
            let input = built(&h, &thread, &DocumentBudget::default_window());
            let material = &input.sections[0];
            assert_eq!(material.tag, TAG_REFERENCE_DOCUMENT);
            assert_eq!(material.attributes, vec![("id".to_string(), id.clone())]);
            assert!(material.body.contains(&id));
            assert!(material.body.contains("could not be read"));
            assert_eq!(material.body, unreadable_document_line(&id));
            assert!(input.document.is_none());
            assert_eq!(tags_of(&input.sections), document_tags());
        }
    }
}

// CVL-FR-QKLY / CVL-FR-03: a document target, with and without a fragment, is
// answered under `discuss-document.md`, which says the material is a reference
// document the application never changes and that no edit is offered.
#[test]
fn a_document_target_selects_the_document_prompt() {
    let id = doc(20);
    let whole = ConversationOrigin::stub_document("t", &id, false);
    let pinned = ConversationOrigin::stub_document("t", &id, true);
    assert_eq!(whole.kind(), OriginKind::DocumentDiscussion);
    assert_eq!(pinned.kind(), OriginKind::DocumentComment);
    assert_eq!(OriginKind::DocumentDiscussion.as_str(), "document_discussion");
    assert_eq!(OriginKind::DocumentComment.as_str(), "document_comment");
    for kind in [OriginKind::DocumentDiscussion, OriginKind::DocumentComment] {
        assert_eq!(prompt_template(kind), DISCUSS_DOCUMENT_PROMPT_TEMPLATE);
    }
    let prompt = DISCUSS_DOCUMENT_PROMPT_TEMPLATE;
    assert!(prompt.contains("**reference document**"));
    assert!(prompt.contains("The application never changes it."));
    assert!(prompt.contains("You offer no edit to the document."));
    assert!(prompt.contains("that passage is the subject"));
    for tool in [
        crate::tools::propose_prompt_changes::NAME,
        crate::tools::propose_draft_changes::NAME,
        crate::tools::propose_change_edits::NAME,
        crate::tools::propose_diagram_changes::NAME,
    ] {
        assert!(!prompt.contains(tool), "discuss-document.md names {tool}");
    }
    // CVL-FR-06: the prompt describes the tags of the document builder.
    let described = super::request_shape::tags_described_by(prompt);
    let expected: std::collections::BTreeSet<String> =
        described_tags(OriginKind::DocumentDiscussion).into_iter().map(str::to_string).collect();
    assert_eq!(described, expected);
    assert_eq!(input_tags(OriginKind::DocumentComment), DOCUMENT_INPUT_TAGS);
}

// CVL-FR-EAIL / CVL-FR-QKLY / CVL-FR-HDQY: a whole-document turn is attached
// the gathering tools, `request_document_export`, `show_surface`,
// `ask_discussion_questions`, and the two HLD read tools and
// `propose_new_change` last, and no other proposal tool and no decision tool.
#[test]
fn a_whole_document_turn_has_the_gathering_tools_and_the_question_tool() {
    let id = doc(21);
    let h = Harness::new(vec![Ok("ok".into())]);
    serve(&id, TEXT);
    let thread = open(&h, &id, None);
    let request = first_request(&h, &thread);
    let mut expected: Vec<&str> = EXPECTED_TOOLS.to_vec();
    expected.push(DISCUSSION_ONLY_TOOL);
    expected.extend(PLAN_WORK_TAIL);
    assert_eq!(request.tools.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), expected);
    assert_eq!(request.instructions, compile_prompt(OriginKind::DocumentDiscussion, "", ""));
    assert_eq!(tags_of(&request.input), document_tags());
    assert_eq!(request.input[0].body, TEXT);
}

// CVL-FR-EAIL / CVL-FR-HDQY: a fragment turn on a document has no
// `ask_discussion_questions`, no other proposal tool, and no decision tool,
// under the same prompt. It has the plan-work tools after the gathering tools.
#[test]
fn a_document_fragment_turn_has_the_gathering_tools_alone() {
    let id = doc(22);
    let h = Harness::new(vec![Ok("ok".into())]);
    serve(&id, TEXT);
    let thread = open(&h, &id, Some(fragment(&id, 2, 8)));
    let request = first_request(&h, &thread);
    let mut expected: Vec<&str> = EXPECTED_TOOLS.to_vec();
    expected.extend(PLAN_WORK_TAIL);
    assert_eq!(request.tools.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), expected);
    assert_eq!(request.instructions, compile_prompt(OriginKind::DocumentComment, "", ""));
    // AGC-FR-PEXY: a small document is whole with a fragment too.
    assert_eq!(request.input[0].body, TEXT);
    assert!(!request.input[0].truncated);
}

// CMS-FR-NORF / AGC-FR-QKUE: a malformed id that reaches the builder is never
// shown to the model; the section says the document could not be read.
#[test]
fn a_malformed_id_is_not_shown_in_the_material() {
    let material = document_material("../secret/notes.md", None, &DocumentBudget::default_window());
    let section = material.section.expect("a section");
    assert_eq!(section.attributes, vec![("id".to_string(), "invalid".to_string())]);
    assert!(!section.body.contains("secret"), "{}", section.body);
    assert!(material.document.is_none());
}

// CVL-FR-AAPA: the `reference_document` section counts as the document in the
// context split, and not as history.
#[test]
fn the_reference_document_counts_as_the_document_in_the_split() {
    let id = doc(23);
    let h = Harness::new(vec![]);
    serve(&id, TEXT);
    let thread = open(&h, &id, None);
    let input = built(&h, &thread, &DocumentBudget::default_window());
    let split = crate::agent_conversations::context_figures::split_of_sections(0, &input.sections);
    assert!(split.document > 0, "{split:?}");
    let only_history =
        crate::agent_conversations::context_figures::split_of_sections(0, &input.sections[1..2]);
    assert_eq!(split.history, only_history.history);
}

// AGC-FR-QCVC: the estimate of a document target whose text cannot be read
// gives no document, a zero document part of the split, and no limit passed.
#[test]
fn the_estimate_of_an_unreadable_document_has_no_document() {
    let id = doc(24);
    let h = super::document_limit::window_harness(Vec::new(), Some(10_000), 1);
    crate::documents::set_test_document(&id, Err(crate::documents::DocumentsError::Unavailable));
    let thread = open(&h, &id, None);
    let context = estimate_impl(
        &h.app.handle().clone(),
        Roots::same(&h.root()),
        PROJECT_KEY,
        target(&id),
        Some(&thread.id),
        None,
    );
    assert_eq!(context.document, None);
    assert_eq!(context.split.document, 0);
    assert!(!context.above_limit);
    assert!(context.split.history > 0, "the notice and the comment are history");
}

// AGC-FR-QCVC / CMS-FR-NORF: the estimate command refuses a malformed
// document id with `document_not_found`.
#[test]
fn the_estimate_command_refuses_a_malformed_document_id() {
    let h = Harness::new(vec![]);
    h.app.state::<ProjectState>().set_root(h.root().path().to_path_buf());
    h.app.state::<ProjectState>().set_anchor(PROJECT_KEY.into());
    let result = estimate_discussion_context(
        DiscussionTarget::Document { document_id: "../x".into() },
        None,
        None,
        h.app.handle().clone(),
        h.app.state::<ProjectState>().into(),
    );
    assert_eq!(result.map(|_| ()), Err(crate::comments::ERR_DOCUMENT_NOT_FOUND.to_string()));
    let id = doc(25);
    let accepted = estimate_discussion_context(
        target(&id),
        None,
        None,
        h.app.handle().clone(),
        h.app.state::<ProjectState>().into(),
    );
    assert!(accepted.is_ok(), "{accepted:?}");
}

// AGC-FR-DWOM / AGC-FR-LDTX: the document language of a document target is
// detected from the text of the document; a document that cannot be read has
// the language English.
#[test]
fn the_document_language_comes_from_the_document_text() {
    let id = doc(26);
    let h = Harness::new(vec![]);
    let polish = "Dokument opisuje, jak aplikacja zapisuje komentarze autora i jak agent \
                  odpowiada na nie w tym samym wątku rozmowy.";
    serve(&id, polish);
    let root = h.root();
    let roots = Roots::same(&root);
    assert_eq!(
        crate::agent_conversations::document_language::target_text(roots, &target(&id), None)
            .as_deref(),
        Some(polish)
    );
    let found = crate::agent_conversations::document_language::document_language(
        roots,
        &target(&id),
        Some(&fragment(&id, 0, 4)),
    );
    assert_eq!(found.name, "Polish");
    let missing = crate::agent_conversations::document_language::document_language(
        roots,
        &target(&doc(27)),
        None,
    );
    assert_eq!(missing.name, "English");
    assert_eq!(missing.basis.label(), "unreadable");
}
