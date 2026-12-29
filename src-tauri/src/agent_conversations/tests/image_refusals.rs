//! A model that refuses the pictures of a turn (CVL-FR-UONV, CVL-FR-AECA,
//! CVL-FR-NSSA, CVL-FR-QWIB, AAP-FR-EPOL).

use rig::completion::message::UserContent;

use super::context_limits::refused_request;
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
