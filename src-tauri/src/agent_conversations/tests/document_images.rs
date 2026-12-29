//! The images of a document in a turn: with the document under discussion
//! (AGC-FR-MOQP, AGC-FR-YLNR, AGC-FR-FYVS), through `view_image`
//! (CVL-FR-ONOG, ERP-FR-LMMT), and out of each edit (CVL-FR-EZRH).

use rig::completion::message::{DocumentSourceKind, UserContent};

use super::replay_turns::next_turn;
use super::*;
use crate::document_images::tests::{data_uri, png};

fn write(h: &Harness, path: &str, bytes: &[u8]) {
    let path = h.root().path().join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// The content of a user message in short: the text, and the data of an image.
fn parts_of(message: &rig::completion::Message) -> Vec<Result<String, String>> {
    let rig::completion::Message::User { content } = message else { return Vec::new() };
    content
        .iter()
        .filter_map(|part| match part {
            UserContent::Text(text) => Some(Ok(text.text.clone())),
            UserContent::Image(image) => match &image.data {
                DocumentSourceKind::Base64(data) => Some(Err(data.clone())),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn images_in(message: &rig::completion::Message) -> Vec<String> {
    parts_of(message).into_iter().filter_map(Result::err).collect()
}

fn text_in(message: &rig::completion::Message) -> String {
    parts_of(message).into_iter().filter_map(Result::ok).collect()
}

fn dispatch(h: &Harness, thread: &Discussion) -> AgentTurn {
    let turn = h
        .dispatch("arch", ConversationOrigin::of(thread), &thread.comments[0].id)
        .expect("dispatch");
    let terminal = wait_for_terminal(h, &turn.id);
    h.join_turns();
    terminal
}

fn view(document: &str, image: &str) -> ScriptedReply {
    ScriptedReply::calls("view_image", serde_json::json!({ "document": document, "image": image }))
}

/// A thread on `spec.md`, which has an image file, an embedded image, and a web
/// image. Gives the base64 text of the embedded one.
fn thread_with_images(h: &Harness) -> (Discussion, String) {
    let (uri, encoded) = data_uri("e");
    write(h, "img/login.png", &png("login"));
    let source = format!(
        "# Spec\n\n![Login](img/login.png)\n\nBetween.\n\n![]({uri})\n\n![Logo](https://example.com/l.png)\n"
    );
    (h.seed_artifact_thread("spec.md", &source), encoded)
}

// AGC-FR-35, AGC-FR-36, AGC-FR-MOQP, AGC-FR-YLNR, AGC-FR-FYVS, CVL-FR-ONOG,
// ERP-FR-LMMT: a model that accepts images gets those of the document in place,
// then the one that it asks for after the results of the round. A later turn
// holds a line in the place of the one that was asked for.
#[test]
fn an_image_model_sees_the_images_of_the_document_and_the_one_it_asks_for() {
    let h = Harness::scripted(vec![
        Ok(view("notes.md", "img/plan.png")),
        Ok(ScriptedReply::answer("Seen.")),
        Ok(ScriptedReply::answer("Again.")),
    ]);
    h.app.manage(crate::agent_conversations::replay::ReplayMemory::default());
    h.seed_image_capable_provider();
    h.mount();
    crate::tools::tests::type_every_file(&h.root());
    h.create_agent("arch", "Argue about structure.");
    let (thread, encoded) = thread_with_images(&h);
    write(&h, "img/plan.png", &png("plan"));
    write(&h, "notes.md", b"![Plan](img/plan.png)\n");

    let turn = dispatch(&h, &thread);
    assert_eq!(turn.state, AgentTurnState::Delivered);
    assert!(!turn.images_omitted);

    let exchanges = h.seam.exchanges();
    let login = super::images::encoded(&png("login"));
    let plan = super::images::encoded(&png("plan"));
    assert_eq!(images_in(&exchanges[0][0]), vec![login.clone(), encoded.clone()]);
    let opening = text_in(&exchanges[0][0]);
    assert!(!opening.contains(&encoded[..40]), "no bytes as text: {opening}");
    let login_at = opening.find("![Login](img/login.png) [image: img/login.png \"Login\"]");
    assert!(login_at < opening.find("Between."), "the reference stays: {opening}");
    assert!(
        opening.contains("\"Logo\", not shown: web address, not loaded]"),
        "the image that is not there has its reason: {opening}"
    );

    let round = &exchanges[1];
    let results = tool_results(round);
    assert_eq!(results.len(), 1);
    assert!(results[0].contains("\"shown\":true"), "{results:?}");
    let last = round.last().expect("the image message");
    assert_eq!(
        parts_of(last),
        vec![Ok("[view_image: img/plan.png \"Plan\" of notes.md]".to_string()), Err(plan.clone())]
    );

    next_turn(&h, &thread, "@arch and now?", 5);
    let later = &h.seam.exchanges()[2];
    let all: Vec<String> = later.iter().flat_map(images_in).collect();
    assert_eq!(all, vec![login, encoded], "the document alone brings its images again");
    let text: String = later.iter().map(text_in).collect();
    assert!(
        text.contains("Call view_image again"),
        "{:?}",
        later.iter().skip(1).map(text_in).collect::<Vec<_>>()
    );
}

// AGC-FR-37, AGC-FR-YLNR, VIM-FR-JJOB, CVL-FR-UGPP, CVL-FR-EZRH: a text model gets
// a line for each image, `view_image` refuses, and an edit with the mark is
// refused before a proposal exists.
#[test]
fn a_text_model_gets_lines_and_no_edit_holds_a_mark() {
    let mark = "data:image/png;base64,[image-3fa9c1d2-left-out]";
    let h = Harness::scripted(vec![
        Ok(view("spec.md", "img/login.png")),
        Ok(ScriptedReply::calls("read_file", serde_json::json!({ "path": "spec.md" }))),
        Ok(ScriptedReply::calls(
            "propose_prompt_changes",
            serde_json::json!({
                "path": "spec.md",
                "message": "Shorter.",
                "changes": [{ "old_text": "Between.", "new_text": format!("![]({mark})") }],
            }),
        )),
        Ok(ScriptedReply::answer("Done.")),
    ]);
    h.seed_verified_provider();
    h.mount();
    crate::tools::tests::type_every_file(&h.root());
    h.create_agent("arch", "Argue about structure.");
    let (thread, encoded) = thread_with_images(&h);
    let turn = dispatch(&h, &thread);
    assert_eq!(turn.state, AgentTurnState::Delivered, "the refused edit did not end the turn");
    assert!(turn.images_omitted);

    let exchanges = h.seam.exchanges();
    let last = exchanges.last().unwrap();
    assert!(last.iter().all(|message| images_in(message).is_empty()));
    assert!(!format!("{last:?}").contains(&encoded[..40]), "no bytes of an image as text");
    let opening = text_in(&last[0]);
    assert!(
        opening.contains("[image: img/login.png \"Login\" (image/png, 13 bytes), not shown]"),
        "{opening}"
    );
    let results = tool_results(last);
    assert!(results[0].contains("does not accept images"), "{results:?}");
    assert!(results[1].contains("does not accept images.]"), "the image list: {results:?}");
    assert!(results[2].contains("Leave the line with the picture out"), "{results:?}");
}

// AGC-FR-MOQP, AGC-FR-YLNR: the first 20 images are image parts.
#[test]
fn a_document_brings_twenty_images_at_most() {
    let h = Harness::new(Vec::new());
    write(&h, "a.png", &png("a"));
    let mut source = String::new();
    for n in 0..22 {
        write(&h, &format!("i{n}.png"), &png("x"));
        source.push_str(&format!("![n{n}](i{n}.png)\n"));
    }
    // A second reference to an image adds nothing.
    source.push_str("![n0](i0.png)\n");
    let thread = h.seed_artifact_thread("many.md", &source);
    let sections = build_input(
        Roots::same(&h.root()),
        &ConversationOrigin::of(&thread),
        &thread.comments[0].id,
    );
    let artifact = section_of(&sections, TAG_ARTIFACT);
    assert_eq!(super::images::image_parts(artifact).len(), 20);
    assert_eq!(artifact.body.matches("See it with view_image.]").count(), 2);
    assert!(artifact.body.ends_with("![n0](i0.png)\n"), "{}", artifact.body);
}

// AGC-FR-FYVS, AGC-FR-BORR: the passage around a fragment that stands after an
// embedded image is the passage around the same words.
#[test]
fn a_fragment_after_an_embedded_image_keeps_its_place() {
    let text = format!("![]({})\n{}TARGET\n", data_uri("e").0, "filler line\n".repeat(2_000));
    let reduced = crate::document_images::reduce(&text);
    let start = text[..text.find("TARGET").unwrap()].chars().count();
    let at = reduced.offset_of(start);
    let words: String = reduced.text.chars().skip(at).take(6).collect();
    assert_eq!(words, "TARGET");

    let h = Harness::new(Vec::new());
    let id = format!("doc-{:032x}", 0xd1a6);
    crate::documents::set_test_document(
        &id,
        Ok(crate::documents::ReferenceText {
            name: "m.md".into(),
            text: text.clone(),
            ..Default::default()
        }),
    );
    let budget = DocumentBudget { window: 1_000, percent: 10, history_percent: 20 };
    let material = document_material(&h.root(), &id, Some((start, start + 6)), &budget);
    let body = material.section.expect("a section").body;
    assert!(body.contains("TARGET"), "{body}");
}
