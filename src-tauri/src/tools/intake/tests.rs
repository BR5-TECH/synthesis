//! The words and the wait of the intake tools (`ITL-intake-tools.md`). The rules of
//! the intake have their tests in `factory::intake`.

use std::sync::Arc;

use tauri::test::MockRuntime as Mock;
use tauri::Manager as _;

use super::*;
use crate::comments::Discussion;
use crate::factory::intake::model::{Work, WorkKind};
use crate::factory::intake::turns::{Turns, TurnsSeam};
use crate::factory::orchestrator::tests_fake::flow_harness;

fn view(state: RequestState, status: Option<ItemStatus>) -> RequestView {
    let work = |status: ItemStatus| Work {
        kind: WorkKind::Task,
        id: "t1".into(),
        title: "T".into(),
        status: status.as_str(),
        pull_request: None,
        needs_go: false,
        finished: false,
    };
    RequestView {
        id: "r1".into(),
        title: "Fix".into(),
        text: "Text".into(),
        links: Vec::new(),
        source: RequestSource::ExternalAgent { connection_id: "c1".into(), name: "claude".into() },
        created_at: "2026-01-01T00:00:00Z".into(),
        discussion_id: "d1".into(),
        state,
        failure: None,
        questions_context: None,
        questions: Vec::new(),
        proposed: Vec::new(),
        work: status.map(work).into_iter().collect(),
        messages: Vec::new(),
    }
}

// ITL-FR-CWIJ: each state says what is next, and approved work that waits for the
// author says so.
#[test]
fn each_state_says_what_is_next() {
    use RequestState::*;
    for (state, status, says) in [
        (InWork, None, "`wait_seconds`"),
        (NeedsAnswers, None, "Ask your user each question"),
        (WaitsForGo, None, "The author gives the Go in Synthesis."),
        (Planned, None, "There is nothing to do."),
        (Planned, Some(ItemStatus::AwaitingAuthor), "asks the author a question"),
        (Planned, Some(ItemStatus::Failed), "A run failed"),
        (Planned, Some(ItemStatus::AwaitingMerge), "waits for its merge"),
        (Done, None, "finished"),
        (Declined, None, "do not send it again"),
        (Answered, None, "proposed no work"),
        (Failed, None, "`failure`"),
    ] {
        let next = next_of_view(&view(state, status));
        assert!(next.contains(says), "{state:?} {status:?}: {next}");
    }
}

// ITL-FR-LMEL, ITL-FR-XRVQ, TLC-FR-11: each refusal says what makes the next call
// succeed, or that none does.
#[test]
fn each_refusal_says_what_to_do() {
    for (code, retryable, says) in [
        (ERR_NO_PLAN, false, "Settings → GitHub and delivery → Delivery"),
        (ERR_REQUEST_CLOSED, false, "Send a new request"),
        (ERR_NO_OPEN_QUESTIONS, true, "Read the request again"),
        (ERR_QUESTIONS_OPEN, true, "send `answers`"),
        (ERR_ANSWERS_INCOMPLETE, true, "Question 2 has no answer. Nothing was recorded."),
        (ERR_UNKNOWN_REQUEST, true, "with no id for the list"),
        ("factory_state_unavailable", true, "could not be read or written now"),
    ] {
        let refusal = refused(FactoryError::new(code, "Question 2 has no answer."));
        assert_eq!((refusal.code.as_str(), refusal.retryable), (code, retryable));
        assert!(refusal.message.contains(says), "{code}: {}", refusal.message);
    }
}

/// Turns that start and do not end.
struct Endless;

impl Turns<Mock> for Endless {
    fn runs_in(&self, _: &AppHandle<Mock>, _: &str) -> bool {
        false
    }

    fn ended(&self, _: &AppHandle<Mock>, _: &str) -> Option<Option<String>> {
        None
    }

    fn start(&self, _: &AppHandle<Mock>, _: &Discussion, _: &str) -> Result<String, String> {
        Ok("t1".into())
    }
}

// ITL-FR-KALX, ITL-FR-PZMN: a read waits for the end of the work, at most 45
// seconds, and not at all where the call gives no time. The names of the answer
// have the form of the arguments.
#[tokio::test(start_paused = true)]
async fn a_read_waits_for_the_work_up_to_its_limit() {
    let h = flow_harness();
    h.app.manage(TurnsSeam::<Mock>(Arc::new(Endless)));
    let source = RequestSource::ExternalAgent { connection_id: "c1".into(), name: "claude".into() };
    let base = Base { app: h.handle(), source };
    let sent = SubmitArgs { title: "Fix".into(), text: "Text".into(), links: None };
    let id = base.clone().submit(sent).await.unwrap()["request_id"].as_str().unwrap().to_string();
    let read =
        |wait_seconds| base.clone().read(ReadArgs { request_id: Some(id.clone()), wait_seconds });
    let seconds = |since: tokio::time::Instant| since.elapsed().as_secs();

    let start = tokio::time::Instant::now();
    let answer = read(None).await.unwrap();
    assert_eq!((seconds(start), &answer["request"]["state"]), (0, &json!("in_work")));
    assert_eq!(answer["request"]["source"]["connection_id"], "c1");
    assert!(
        answer["request"]["created_at"].is_string() && answer["request"]["createdAt"].is_null()
    );

    let start = tokio::time::Instant::now();
    read(Some(9_999)).await.unwrap();
    assert_eq!(seconds(start), 45);

    let start = tokio::time::Instant::now();
    let end = async {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let home = crate::factory::orchestrator::store::home(&h.handle()).unwrap();
        crate::factory::intake::update(&home, |file| {
            file.requests[0].inputs.clear();
            Ok(())
        })
        .unwrap();
    };
    let (answer, ()) = tokio::join!(read(Some(45)), end);
    assert_eq!(answer.unwrap()["request"]["state"], "answered");
    assert!((3..5).contains(&seconds(start)));
}
