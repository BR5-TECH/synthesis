//! A model that refuses the pictures of a turn (CVL-FR-UONV, CVL-FR-AECA,
//! CVL-FR-NSSA, CVL-FR-QWIB, AAP-FR-EPOL).

use rig::completion::message::UserContent;

use super::context_limits::{refusal, refused_request};
use super::images::{encoded, open_task_discussion, png_bytes, task_with_two_embedded_images};
use super::*;
use crate::project_settings::ai_image_checks::{load_ai_image_checks, ImageCheckResult};

/// The images of each call that reached the model.
fn images_of_calls(h: &Harness) -> Vec<usize> {
    let is_image = |part: &&UserContent| matches!(part, UserContent::Image(_));
    h.seam
        .exchanges()
        .iter()
        .map(|exchange| {
            exchange
                .iter()
                .map(|message| match message {
                    rig::completion::Message::User { content } => {
                        content.iter().filter(is_image).count()
                    }
                    _ => 0,
                })
                .sum()
        })
        .collect()
}

fn failure(status: u16, message: &str) -> CallFailure {
    CallFailure {
        status: Some(status),
        provider_message: Some(message.to_string()),
        ..CallFailure::new(FAIL_UNREACHABLE, class::HTTP_STATUS)
    }
}

// CVL-FR-UONV: which failures are an image refusal. A server error is one only where its
// message names the image, as llama.cpp does.
#[test]
fn the_status_and_the_message_tell_an_image_refusal() {
    let with = opening_exchange(&image_check_request(), true);
    let without = opening_exchange(&image_check_request(), false);
    let hint = "image input is not supported - hint: you may need to provide the mmproj";
    for (status, message, refused) in [
        (400, "bad request", true),
        (404, "No endpoints found that support image input", true),
        (413, "", true),
        (415, "", true),
        (422, "", true),
        (500, hint, true),
        (500, "internal error", false),
        (401, hint, false),
        (429, hint, false),
        (400, "prompt is too long: 250000 tokens", false),
    ] {
        let failure = failure(status, message);
        assert_eq!(is_image_refusal(&failure, &with), refused, "{status} {message}");
        assert!(!is_image_refusal(&failure, &without), "{status}: no image, no refusal");
    }
}

/// One turn on a task with two pictures.
fn turn(h: &Harness, task_id: &str) -> AgentTurn {
    let discussion = open_task_discussion(h, task_id, "@arch what does this say?");
    let dispatched = h
        .dispatch("arch", ConversationOrigin::of(&discussion), &discussion.comments[0].id)
        .expect("dispatched");
    let terminal = wait_for_terminal(h, &dispatched.id);
    h.join_turns();
    terminal
}

fn harness(provider: &str, replies: Vec<Result<ScriptedReply, &'static str>>) -> (Harness, String) {
    let h = Harness::scripted(replies);
    h.mount();
    let (task_id, _, _) = task_with_two_embedded_images(&h);
    h.seed_second_provider(provider);
    h.create_plain_agent("arch");
    (h, task_id)
}

const REFUSED: Result<ScriptedReply, &str> = Err(SCRIPTED_STRUCTURED);

fn answer() -> Result<ScriptedReply, &'static str> {
    Ok(ScriptedReply::answer("Answered."))
}

// CVL-FR-UONV, CVL-FR-AECA, CVL-FR-NSSA, CVL-FR-QWIB, AAP-FR-EPOL: nobody declares what the
// model takes, so it gets the pictures. It refuses them, and the turn gives its answer
// without them. A refusal of the good picture turns images off for the model. An answer
// to it leaves them on, because the pictures of the turn were at fault. A check that
// says nothing leaves them on too.
#[test]
fn a_refusal_costs_no_answer_and_a_check_decides_about_the_model() {
    for (provider, check, found, next) in [
        ("custom", Some(400), "unsupported", 0),
        ("openai", Some(404), "unsupported", 0),
        ("anthropic", Some(400), "unsupported", 0),
        ("openai", None, "supported", 2),
        ("openai", Some(429), "not known", 2),
    ] {
        let last = if check.is_some() { REFUSED } else { answer() };
        let (h, task_id) = harness(provider, vec![REFUSED, answer(), last, answer()]);
        h.seam.push_structured(refused_request(400, "no image input"));
        if let Some(status) = check {
            h.seam.push_structured(refused_request(status, "no image input"));
        }
        let first = turn(&h, &task_id);
        assert_eq!(first.state, AgentTurnState::Delivered, "{provider} {found}");
        assert!(first.images_omitted, "{provider} {found}");
        assert_eq!(images_of_calls(&h), [2, 0, 1], "{provider} {found}");
        let without = format!("{:?}", h.seam.exchanges()[1]);
        assert!(without.contains("flow diagram") && without.contains("not shown"), "{without}");
        assert!(!without.contains(&encoded(&png_bytes("first"))));
        assert!(without.contains("say that you could not see it"), "{without}");
        // Some chat templates refuse two messages of the author in a row.
        assert_eq!(h.seam.exchanges()[1].len(), 1);

        let record = find(
            &records_where("turnId", &first.id),
            "the model refused the pictures of a turn; the turn went on without them",
        );
        assert_eq!(
            (field(&record, "status").as_str(), field(&record, "imageCheck").as_str()),
            ("400", found)
        );

        // The next turn knows it.
        let second = turn(&h, &task_id);
        assert_eq!(second.images_omitted, next == 0, "{provider} {found}");
        assert_eq!(images_of_calls(&h)[3], next, "{provider} {found}");
        let stored = load_ai_image_checks(&h.root());
        let kept = provider == "custom" && next == 0;
        assert_eq!(stored.iter().any(|c| c.result == ImageCheckResult::Unsupported), kept);
        crate::ai_api::forget_image_refusals_for_test();
    }
}

// CVL-FR-UONV, CVL-FR-NSSA: where the call without the pictures fails too, they were not
// the cause. The turn fails, no check runs, and the next turn sends pictures again. A
// status that says nothing of the request itself gives no second call.
#[test]
fn a_failure_that_the_pictures_did_not_cause_turns_nothing_off() {
    let (h, task_id) = harness("openai", vec![REFUSED, REFUSED, answer()]);
    h.seam.push_structured(refused_request(400, "bad request"));
    h.seam.push_structured(refused_request(400, "bad request"));
    assert_eq!(turn(&h, &task_id).state, AgentTurnState::Failed);
    assert_eq!(images_of_calls(&h), [2, 0]);
    assert!(!turn(&h, &task_id).images_omitted);
    assert_eq!(images_of_calls(&h)[2], 2);

    let (h, task_id) = harness("openai", vec![Err(FAIL_REJECTED)]);
    assert_eq!(turn(&h, &task_id).state, AgentTurnState::Failed);
    assert_eq!(images_of_calls(&h), [2]);
}

// CVL-FR-UONV, CVL-FR-AECA: a picture of `view_image` goes out of the rounds too, its line
// says so, and the tool refuses for the rest of the turn.
#[test]
fn a_refusal_in_a_later_round_removes_a_viewed_picture() {
    let view = || {
        let arguments = serde_json::json!({ "document": "notes.md", "image": "plan.png" });
        Ok(ScriptedReply::calls("view_image", arguments))
    };
    let h = Harness::scripted(vec![view(), REFUSED, view(), REFUSED, answer()]);
    h.mount();
    h.seed_second_provider("openai");
    h.create_plain_agent("arch");
    crate::tools::tests::type_every_file(&h.root());
    std::fs::write(h.root().path().join("plan.png"), png_bytes("plan")).unwrap();
    std::fs::write(h.root().path().join("notes.md"), "![Plan](plan.png)\n").unwrap();
    h.seam.push_structured(refused_request(400, "no image input"));
    h.seam.push_structured(refused_request(400, "no image input"));
    let (terminal, _) = run_one(&h, "arch");
    assert_eq!(terminal.state, AgentTurnState::Delivered);
    // The view, the refused call, the call without it, the check, and the last call.
    assert_eq!(images_of_calls(&h), [0, 1, 0, 1, 0]);
    let last = h.seam.exchanges().pop().unwrap();
    assert!(format!("{last:?}").contains("The model did not accept this picture"));
    let results = tool_results(&last);
    assert!(results[0].contains("shown") && results[1].contains("does not accept images"));
}

// CVL-FR-UONV, CVL-FR-QJLU, CVL-FR-NSSA: one turn takes both recoveries, in each order, and
// the check still runs.
#[test]
fn a_turn_recovers_from_a_refusal_and_an_overflow() {
    let overflow = || refusal(400, "prompt is too long: 250000 tokens > 200000 maximum");
    let picture = || refused_request(400, "no image input");
    let summary = || Ok(ScriptedReply::unspoken("SUMMARY"));
    for (first, second, replies) in [
        (picture(), overflow(), vec![REFUSED, REFUSED, summary(), answer(), REFUSED]),
        (overflow(), picture(), vec![REFUSED, summary(), REFUSED, answer(), REFUSED]),
    ] {
        let (h, task_id) = harness("openai", replies);
        [first, second, picture()].into_iter().for_each(|f| h.seam.push_structured(f));
        let discussion = open_task_discussion(&h, &task_id, "An earlier word.");
        let after = crate::comments::add_comment_to(
            &h.root(),
            crate::comments::ThreadRef::discussion(&task_id),
            &discussion.id,
            "@arch and now?".to_string(),
            Vec::new(),
            Vec::new(),
            crate::comments::Stamp { by: &human("ada"), at: "2026-01-01T00:09:00Z" },
        )
        .expect("reply");
        let trigger = after.comments.last().unwrap().id.clone();
        let origin = ConversationOrigin::of(&after);
        let turn = h.dispatch("arch", origin, &trigger).expect("dispatched");
        let terminal = wait_for_terminal(&h, &turn.id);
        h.join_turns();
        assert_eq!(terminal.state, AgentTurnState::Delivered);
        assert!(terminal.images_omitted);
        let record = find(
            &records_where("turnId", &turn.id),
            "the model refused the pictures of a turn; the turn went on without them",
        );
        assert_eq!(field(&record, "imageCheck"), "unsupported");
        crate::ai_api::forget_image_refusals_for_test();
    }
}

// CVL-FR-AECA, ERP-FR-GWPG, ERP-FR-LMMT: a later turn replays neither the line of a refusal
// nor the picture that was refused.
#[test]
fn a_replay_holds_no_line_of_a_refusal() {
    let arguments = serde_json::json!({ "document": "notes.md", "image": "plan.png" });
    let h = Harness::scripted(vec![
        Ok(ScriptedReply::calls("view_image", arguments)),
        REFUSED,
        answer(),
        REFUSED,
        answer(),
    ]);
    h.app.manage(crate::agent_conversations::replay::ReplayMemory::default());
    h.mount();
    h.seed_second_provider("openai");
    h.create_plain_agent("arch");
    crate::tools::tests::type_every_file(&h.root());
    std::fs::write(h.root().path().join("plan.png"), png_bytes("plan")).unwrap();
    std::fs::write(h.root().path().join("notes.md"), "![Plan](plan.png)\n").unwrap();
    h.seam.push_structured(refused_request(400, "no image input"));
    h.seam.push_structured(refused_request(400, "no image input"));
    let thread = h.seed_artifact_thread("spec.md", "Some source.");
    let turn = h
        .dispatch("arch", ConversationOrigin::of(&thread), &thread.comments[0].id)
        .expect("dispatched");
    assert_eq!(wait_for_terminal(&h, &turn.id).state, AgentTurnState::Delivered);
    h.join_turns();
    super::replay_turns::next_turn(&h, &thread, "@arch and now?", 5);
    let exchanges = h.seam.exchanges();
    assert!(format!("{:?}", exchanges[2]).contains(PICTURES_REFUSED_LINE), "turn 1 got the line");
    let later = format!("{:?}", exchanges[4]);
    assert!(later.contains("view_image: plan.png"), "the round is replayed: {later}");
    assert!(!later.contains(PICTURES_REFUSED_LINE), "{later}");
}
