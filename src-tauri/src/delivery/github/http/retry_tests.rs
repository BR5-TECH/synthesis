//! The tests of the type of a failed tracker request and of the resend
//! (`GDP-github-delivery-plan.md` GDP-FR-MHKY, GDP-FR-CJVB, GDP-FR-WMQK,
//! GDP-FR-PKOL, GDP-FR-LQWE, GDP-FR-CZSY). A recording transport gives each
//! answer, and a pacer records each wait, so no test sleeps or sends a request.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use super::super::tests::{Recorder, SECRET};
use super::super::*;
use super::*;
use crate::http::HttpError;

/// A pacer that records each wait and sleeps for none.
#[derive(Default)]
struct Recorded {
    waits: Mutex<Vec<Duration>>,
}

impl Pacer for Recorded {
    fn sleep(&self, wait: Duration) {
        self.waits.lock().unwrap().push(wait);
    }
    fn fraction(&self) -> f64 {
        1.0
    }
    fn now(&self) -> u64 {
        1_700_000_000
    }
}

struct Harness {
    tracker: GithubTracker,
    recorder: Arc<Mutex<Recorder>>,
    pacer: Arc<Recorded>,
    records: Arc<Mutex<Vec<AttemptRecord>>>,
}

impl Harness {
    fn waits(&self) -> Vec<Duration> {
        self.pacer.waits.lock().unwrap().clone()
    }
    /// Each request as its method and its address.
    fn sent(&self) -> Vec<(String, String)> {
        let r = self.recorder.lock().unwrap();
        r.requests.iter().map(|v| (v.method.clone(), v.url.clone())).collect()
    }
}

/// An adapter of `acme/widgets` whose transport gives `scripted` first and
/// then `answers` with status 200.
fn harness(scripted: Vec<Result<Answer, HttpError>>, answers: Vec<Value>) -> Harness {
    let recorder = Arc::new(Mutex::new(Recorder {
        answers: answers.into(),
        scripted: scripted.into(),
        ..Default::default()
    }));
    let pacer = Arc::new(Recorded::default());
    let records = Arc::new(Mutex::new(Vec::new()));
    let sink = records.clone();
    let mut tracker = GithubTracker::new(
        TrackerRepository {
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
        },
        SECRET.into(),
    );
    tracker.transport = Some(recorder.clone());
    tracker.pacer = pacer.clone();
    tracker.attempt_log =
        Some(Arc::new(move |r: &AttemptRecord| sink.lock().unwrap().push(r.clone())));
    Harness { tracker, recorder, pacer, records }
}

fn status(code: u16, headers: &[(&str, &str)], body: &str) -> Result<Answer, HttpError> {
    Ok(Answer {
        status: code,
        headers: headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
        body: body.into(),
        held_for: None,
    })
}

fn new_issue(title: &str) -> NewIssue {
    NewIssue {
        title: title.into(),
        body: "B".into(),
        issue_type: None,
        milestone: None,
        labels: Vec::new(),
    }
}

fn created(number: u64, title: &str, created_at: &str) -> Value {
    json!({ "number": number, "id": 9000 + number, "node_id": format!("I_{number}"),
            "title": title, "body": "B", "state": "open", "created_at": created_at,
            "html_url": format!("https://github.com/acme/widgets/issues/{number}"),
            "updated_at": created_at })
}

const REPO: &str = "https://api.github.com/repos/acme/widgets";

// GDP-FR-MHKY: each failed answer gets its type. Which answer is a limit
// answer is the rule of `github_gate`.
#[test]
fn a_failed_answer_is_typed() {
    let now = 1_000;
    let fault = |code, headers: &[(&str, &str)], body| {
        status_fault(&status(code, headers, body).unwrap(), now)
    };
    assert_eq!(fault(429, &[], "").code, ERR_RATE_LIMITED);
    for code in [500, 502, 503, 504] {
        assert_eq!(fault(code, &[], "").code, ERR_UNAVAILABLE, "status {code}");
    }
    for code in [400, 401, 403, 404, 410, 422, 501] {
        let refused = fault(code, &[], "");
        assert_eq!(refused.code, ERR_REQUEST_FAILED, "status {code}");
        assert_eq!(refused.wire(), format!("{ERR_REQUEST_FAILED}#{code}"));
        assert!(!refused.temporary());
    }
}

// GDP-FR-MHKY: a request with no answer is `github_unreachable`, and a TLS
// refusal keeps its own code and is not temporary. A GraphQL `RATE_LIMITED`
// error is a rate limit.
#[test]
fn a_request_with_no_answer_and_a_graphql_limit_are_typed() {
    assert!(transport_fault(&HttpError::Timeout, 0).temporary());
    assert_eq!(
        transport_fault(&HttpError::Transport, 0).code,
        crate::github_polling::records::ERR_GITHUB_UNREACHABLE
    );
    let tls = HttpError::Tls(crate::tls::TlsFailure::new("h", crate::tls::TlsCause::Expired));
    assert!(!transport_fault(&tls, 0).temporary());
    let fault = |value: Value| graphql_fault(&value, &Answer::default(), 0);
    let limited = fault(json!({ "errors": [{ "type": "RATE_LIMITED" }] })).unwrap();
    assert_eq!(
        (limited.code.as_str(), limited.graphql_type.as_deref()),
        (ERR_RATE_LIMITED, Some("RATE_LIMITED"))
    );
    assert_eq!(fault(json!({ "errors": [{ "type": "NOT_FOUND" }] })), None);
}

// GDP-FR-CJVB: the random wait is at most 1 s before the first resend, and it
// doubles up to 20 s. A wait that GitHub names is kept.
#[test]
fn the_wait_doubles_and_respects_a_named_wait() {
    let s = Duration::from_secs;
    assert_eq!(wait_before(2, 1.0, None), s(1));
    assert_eq!(wait_before(3, 1.0, None), s(2));
    assert_eq!(wait_before(4, 1.0, None), s(4));
    assert_eq!(wait_before(9, 1.0, None), s(20));
    assert_eq!(wait_before(2, 0.0, None), s(0));
    assert_eq!(wait_before(2, 0.5, None), Duration::from_millis(500));
    assert_eq!(wait_before(2, 1.0, Some(s(30))), s(30));
    assert_eq!(wait_before(2, 1.0, Some(s(600))), s(600));
    assert_eq!(wait_before(4, 1.0, Some(Duration::from_millis(100))), s(4));
}

// GDP-FR-CJVB, GDP-FR-CZSY: a read that fails with a temporary error goes
// again after a wait, and each failed attempt is reported with no request
// text.
#[test]
fn a_read_goes_again_after_a_temporary_failure() {
    let h = harness(
        vec![status(503, &[], ""), Err(HttpError::Timeout)],
        vec![
            json!({ "data": { "repository": { "issueTypes": { "nodes": [{ "name": "Bug" }] } } } }),
        ],
    );
    assert_eq!(h.tracker.list_issue_types().unwrap(), ["Bug"]);
    assert_eq!(h.sent().len(), 3);
    assert_eq!(h.waits(), [Duration::from_secs(1), Duration::from_secs(2)]);
    let records = h.records.lock().unwrap().clone();
    assert_eq!(records.len(), 2);
    assert_eq!(
        (records[0].code.as_str(), records[0].status, records[0].attempt),
        (ERR_UNAVAILABLE, Some(503), 1)
    );
    assert_eq!(records[1].code, crate::github_polling::records::ERR_GITHUB_UNREACHABLE);
}

// GDP-FR-CJVB: a request makes 4 attempts at most, and then fails with the
// last error. The last attempt reports no wait.
#[test]
fn a_request_stops_after_four_attempts() {
    let h = harness((0..6).map(|_| status(502, &[], "")).collect(), vec![]);
    let error =
        h.tracker.update_issue(5, &IssueChange { title: Some("T".into()), ..Default::default() });
    assert_eq!(error.unwrap_err(), ERR_UNAVAILABLE);
    assert_eq!(h.sent().len(), MAX_ATTEMPTS as usize);
    assert_eq!(h.waits().len(), 3);
    assert_eq!(h.records.lock().unwrap().last().unwrap().wait, None);
}

// GDP-FR-MHKY, GDP-FR-WMQK: a refusal is not sent again, and its code names
// the status.
#[test]
fn a_refusal_is_not_sent_again() {
    let h = harness(vec![status(422, &[], "{}")], vec![]);
    let error = h.tracker.set_milestone(5, Some(1)).unwrap_err();
    assert_eq!(error, format!("{ERR_REQUEST_FAILED}#422"));
    assert_eq!(h.sent().len(), 1);
    assert!(h.waits().is_empty());
    let message = crate::delivery::github::github_error(&error);
    assert_eq!(message.code, ERR_REQUEST_FAILED);
    assert!(message.message.contains("(HTTP 422)"), "{}", message.message);
}

// GDP-FR-WMQK: a create that gets a 5xx or no answer is not sent again,
// because GitHub can have made the issue. It is `github_outcome_unknown`.
#[test]
fn a_create_with_no_answer_is_not_sent_again() {
    for failure in [status(502, &[], ""), Err(HttpError::Timeout), Err(HttpError::Transport)] {
        let h = harness(vec![failure], vec![]);
        assert_eq!(h.tracker.create_issue(&new_issue("T")).unwrap_err(), ERR_OUTCOME_UNKNOWN);
        assert_eq!(h.sent(), [("POST".to_string(), format!("{REPO}/issues"))]);
        assert!(h.waits().is_empty());
    }
}

// GDP-FR-WMQK, GDP-FR-LQWE: after a rate limit, a lookup finds the issue that
// the first attempt made, and the create is not sent again.
#[test]
fn a_rate_limited_create_looks_before_it_sends_again() {
    let h = harness(
        vec![status(429, &[("retry-after", "3")], "")],
        vec![
            json!({ "login": "octo" }),
            json!([
                created(40, "Other", "2023-11-14T22:13:20Z"),
                created(41, "T", "2023-11-14T22:13:20Z")
            ]),
        ],
    );
    let issue = h.tracker.create_issue(&new_issue("T")).unwrap();
    assert_eq!(issue.number, 41);
    let sent = h.sent();
    assert_eq!(sent.iter().filter(|(m, _)| m == "POST").count(), 1, "one create only: {sent:?}");
    assert_eq!(sent[1], ("GET".to_string(), "https://api.github.com/user".to_string()));
    assert!(
        sent[2].1.contains("creator=octo") && sent[2].1.contains("since=2023-11-14T22:08:20Z"),
        "{}",
        sent[2].1
    );
    assert_eq!(h.waits(), [Duration::from_secs(3)]);
}

// GDP-FR-WMQK, GDP-FR-LQWE: where the lookup finds no issue, the rate-limited
// create goes again. An issue of another title, an older one, and a pull
// request are not taken.
#[test]
fn a_rate_limited_create_sends_again_where_the_lookup_finds_nothing() {
    let mut pull = created(42, "T", "2023-11-14T22:13:20Z");
    pull["pull_request"] = json!({});
    let h = harness(
        vec![status(403, &[], "secondary rate limit")],
        vec![
            json!({ "login": "octo" }),
            json!([
                pull,
                created(43, "T", "2023-11-01T00:00:00Z"),
                created(44, "T2", "2023-11-14T22:13:20Z")
            ]),
            created(45, "T", "2023-11-14T22:13:21Z"),
        ],
    );
    assert_eq!(h.tracker.create_issue(&new_issue("T")).unwrap().number, 45);
    assert_eq!(h.sent().iter().filter(|(m, _)| m == "POST").count(), 2);
}

// GDP-FR-TBON, GDP-FR-LQWE: a token that cannot read its user looks at the
// issues of every user, and a failed lookup creates nothing.
#[test]
fn the_lookup_works_without_a_login_and_a_failed_lookup_creates_nothing() {
    let h =
        harness(vec![status(403, &[], "")], vec![json!([created(7, "T", "2023-11-14T22:13:20Z")])]);
    let found = h.tracker.find_created_issue("T", "2023-11-14T00:00:00Z").unwrap();
    assert_eq!(found.map(|i| i.number), Some(7));
    assert!(!h.sent()[1].1.contains("creator="));

    let h = harness(
        vec![
            status(429, &[], ""),
            Ok(Answer::ok(json!({ "login": "octo" }).to_string())),
            status(404, &[], ""),
        ],
        vec![],
    );
    assert_eq!(
        h.tracker.create_issue(&new_issue("T")).unwrap_err(),
        format!("{ERR_REQUEST_FAILED}#404")
    );
    assert_eq!(h.sent().iter().filter(|(m, _)| m == "POST").count(), 1);
}

// GDP-FR-PKOL: the Project add of an issue that this adapter just created
// goes again on `NOT_FOUND`. For any other issue, `NOT_FOUND` is a refusal.
#[test]
fn a_new_issue_that_github_does_not_know_yet_is_added_again() {
    let not_found =
        json!({ "data": { "addProjectV2ItemById": null }, "errors": [{ "type": "NOT_FOUND" }] });
    let added = json!({ "data": { "addProjectV2ItemById": { "item": { "id": "ITEM_9" } } } });
    let h = harness(vec![], vec![created(9, "T", "x"), not_found.clone(), added]);
    let issue = h.tracker.create_issue(&new_issue("T")).unwrap();
    assert_eq!(h.tracker.add_project_item("PVT_1", &issue.node_id).unwrap(), "ITEM_9");
    assert_eq!(h.sent().len(), 3);
    assert_eq!(h.waits().len(), 1);

    let h = harness(vec![], vec![not_found]);
    assert_eq!(h.tracker.add_project_item("PVT_1", "I_77").unwrap_err(), ERR_REQUEST_FAILED);
    assert_eq!(h.sent().len(), 1);
}

// GDP-FR-PKOL: the sub-issue write of an issue that this adapter just created
// goes again on a 404.
#[test]
fn a_parent_write_of_a_new_issue_goes_again_on_not_found() {
    let h = harness(vec![], vec![created(9, "T", "x")]);
    h.tracker.create_issue(&new_issue("T")).unwrap();
    h.recorder.lock().unwrap().scripted.push_back(status(404, &[], ""));
    h.tracker.set_parent(9, None, Some(3)).unwrap();
    let posts: Vec<_> =
        h.sent().into_iter().filter(|(_, u)| u.ends_with("/issues/3/sub_issues")).collect();
    assert_eq!(posts.len(), 2);

    let h =
        harness(vec![Ok(Answer::ok(json!({ "id": 1 }).to_string())), status(404, &[], "")], vec![]);
    assert_eq!(
        h.tracker.set_parent(8, None, Some(3)).unwrap_err(),
        format!("{ERR_REQUEST_FAILED}#404")
    );
}

// GDP-FR-WMQK: a milestone create goes again after a rate limit, and is not
// sent again after a 5xx.
#[test]
fn a_milestone_create_follows_the_create_rule() {
    let milestone =
        json!({ "number": 3, "html_url": "u", "title": "M", "state": "open", "updated_at": "x" });
    let new = NewMilestone { title: "M".into(), description: String::new(), due: None };
    let h = harness(vec![status(429, &[], "")], vec![milestone]);
    assert_eq!(h.tracker.create_milestone(&new).unwrap().number, 3);
    assert_eq!(h.sent().len(), 2);
    let h = harness(vec![status(500, &[], "")], vec![]);
    assert_eq!(h.tracker.create_milestone(&new).unwrap_err(), ERR_OUTCOME_UNKNOWN);
    assert_eq!(h.sent().len(), 1);
}

// GDP-FR-WMQK: a create whose answer cannot be read can have made the issue,
// so it is `github_outcome_unknown` and is not sent again.
#[test]
fn a_create_with_an_unreadable_answer_is_outcome_unknown() {
    let h = harness(vec![Err(HttpError::Body)], vec![]);
    assert_eq!(h.tracker.create_issue(&new_issue("T")).unwrap_err(), ERR_OUTCOME_UNKNOWN);
    let h = harness(vec![], vec![json!({ "no": "number" })]);
    assert_eq!(h.tracker.create_issue(&new_issue("T")).unwrap_err(), ERR_OUTCOME_UNKNOWN);
    assert_eq!(h.sent().len(), 1);
}

// GDP-FR-CJVB, GTC-FR-ZYFG: a wait that is over 60 s stops the request at once,
// so nothing is sent while GitHub limits the token. A limit that names no time
// waits one minute. A held request waits for the rest of its hold.
#[test]
fn a_long_limit_stops_the_request_and_a_held_one_waits_for_its_end() {
    let types = || json!({ "data": { "repository": { "issueTypes": { "nodes": [] } } } });
    let held = |rest: u64| Err(HttpError::GithubLimited(1_700_000_000 + rest));
    let graphql = |headers: &[(&str, &str)]| {
        status(200, headers, &json!({ "errors": [{ "type": "RATE_LIMITED" }] }).to_string())
    };
    let spent = [("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "1700003000")];
    // A second limit in a row: the gate doubled its hold.
    let doubled =
        status(429, &[], "").map(|a| Answer { held_for: Some(Duration::from_secs(120)), ..a });
    for (name, first, waits) in [
        ("named", status(429, &[("retry-after", "61")], ""), None),
        ("held long", held(3000), None),
        ("unnamed", status(429, &[], ""), Some(60)),
        ("graphql", graphql(&[]), Some(60)),
        ("graphql with a reset", graphql(&spent), None),
        ("held twice as long", doubled, None),
        ("held", held(12), Some(12)),
    ] {
        let h = harness(vec![first], vec![types()]);
        let read = h.tracker.list_issue_types();
        assert_eq!(read.is_ok(), waits.is_some(), "{name}: {read:?}");
        let expected: Vec<Duration> = waits.map(Duration::from_secs).into_iter().collect();
        assert_eq!(h.waits(), expected, "{name}");
        assert_eq!(h.sent().len(), 1 + expected.len(), "{name}");
    }
    let error = crate::delivery::github::github_error("github_rate_limited#3000");
    assert_eq!(error.code, ERR_RATE_LIMITED);
    assert!(error.message.contains("in 50 minutes"), "{}", error.message);
}

// GDP-FR-CJVB, GTC-FR-ZYFG: a limit of one minute, named or not, is waited for
// with the hold of the real gate, and not refused as a longer one.
#[test]
fn a_limit_of_one_minute_at_the_real_gate_is_waited_for() {
    use crate::http::tests::{reply, Loopback};
    let named: &[(&str, &str)] = &[("retry-after", "60")];
    for headers in [named, &[]] {
        let mut h = harness(vec![], vec![]);
        let server = Loopback::serve(vec![reply(429, headers, b"{}")]);
        h.tracker.transport = None;
        h.tracker.api = server.url("");
        h.tracker.graphql = server.url("/graphql");

        let read = h.tracker.rest("GET", "/user", None);

        assert!(read.is_err(), "the pacer does not sleep, so the gate still holds");
        assert_eq!(h.waits().first(), Some(&Duration::from_secs(60)), "{headers:?}");
        assert_eq!(server.requests().len(), 1, "{headers:?}");
    }
}

// GDP-FR-FQSA: the waits of one request add up to 90 s at most. A request
// whose next wait passes that stops with its error.
#[test]
fn the_waits_of_one_request_stay_in_the_budget() {
    let limited = || status(429, &[("retry-after", "60")], "");
    let h = harness(vec![limited(), limited(), limited()], vec![json!({ "data": {} })]);
    assert_eq!(h.tracker.list_issue_types().unwrap_err(), format!("{ERR_RATE_LIMITED}#60"));
    assert_eq!(h.waits(), [Duration::from_secs(60)]);
    assert_eq!(h.sent().len(), 2);
    assert_eq!(WAIT_BUDGET, Duration::from_secs(90));
}

// GDP-FR-FQSA, GDP-FR-WMQK: the lookup inside the resend of a create makes one
// read each, so a rate limit on it adds no waits of its own.
#[test]
fn the_lookup_inside_a_create_is_not_sent_again() {
    let h = harness(
        vec![
            status(429, &[("retry-after", "3")], ""),
            Ok(Answer::ok(json!({ "login": "octo" }).to_string())),
            status(429, &[("retry-after", "3")], ""),
            Ok(Answer::ok(json!([]).to_string())),
            Ok(Answer::ok(created(50, "T", "2023-11-14T22:13:20Z").to_string())),
        ],
        vec![],
    );
    assert_eq!(h.tracker.create_issue(&new_issue("T")).unwrap().number, 50);
    let sent = h.sent();
    let lists = sent.iter().filter(|(_, u)| u.contains("/issues?")).count();
    assert_eq!(lists, 2, "one list read in each of two lookups: {sent:?}");
    assert_eq!(sent.iter().filter(|(m, _)| m == "POST").count(), 2);
    assert_eq!(h.waits().len(), 2);
}

// GDP-FR-LQWE: a lookup never takes an issue that another item of the batch
// holds.
#[test]
fn the_lookup_skips_the_excluded_issues() {
    let h = harness(
        vec![],
        vec![json!({ "login": "octo" }), json!([created(41, "T", "2023-11-14T22:13:20Z")])],
    );
    h.tracker.exclude_from_lookup(&[41]);
    assert_eq!(h.tracker.find_created_issue("T", "2023-11-14T00:00:00Z").unwrap(), None);
}

// GDP-FR-KLDW: a removal or a relation add that goes again counts as done
// where a later attempt answers 404 or 422, because the first attempt can have
// reached GitHub. A first attempt that answers so is still a refusal.
#[test]
fn a_resent_removal_that_finds_nothing_is_done() {
    let h = harness(vec![status(502, &[], ""), status(404, &[], "")], vec![]);
    h.tracker.remove_label(5, "bug").unwrap();
    assert_eq!(h.sent().len(), 2);
    let h = harness(
        vec![
            Ok(Answer::ok(json!({ "id": 7 }).to_string())),
            Err(HttpError::Timeout),
            status(422, &[], ""),
        ],
        vec![],
    );
    h.tracker.add_blocked_by(5, 6).unwrap();
    let h = harness(vec![status(404, &[], "")], vec![]);
    assert_eq!(h.tracker.remove_label(5, "bug").unwrap_err(), format!("{ERR_REQUEST_FAILED}#404"));
}

// GDP-FR-WMQK: a rate-limited create whose lookup finds nothing goes again,
// and a 5xx on that second create is `github_outcome_unknown` with no third.
#[test]
fn a_second_create_with_no_answer_is_not_sent_a_third_time() {
    let h = harness(
        vec![
            status(429, &[], ""),
            Ok(Answer::ok(json!({ "login": "octo" }).to_string())),
            Ok(Answer::ok(json!([]).to_string())),
            status(502, &[], ""),
        ],
        vec![],
    );
    assert_eq!(h.tracker.create_issue(&new_issue("T")).unwrap_err(), ERR_OUTCOME_UNKNOWN);
    let methods: Vec<String> = h.sent().into_iter().map(|(m, _)| m).collect();
    assert_eq!(methods, ["POST", "GET", "GET", "POST"]);
}

// GDP-FR-WMQK: a create that stays rate limited looks before each resend, and
// ends `github_rate_limited`.
#[test]
fn a_create_that_stays_rate_limited_looks_before_each_resend() {
    let limited = || status(429, &[("retry-after", "3")], "");
    let mut scripted = vec![limited(), Ok(Answer::ok(json!({ "login": "octo" }).to_string()))];
    for _ in 0..3 {
        scripted.push(Ok(Answer::ok(json!([]).to_string())));
        scripted.push(limited());
    }
    let h = harness(scripted, vec![]);
    assert_eq!(
        h.tracker.create_issue(&new_issue("T")).unwrap_err(),
        format!("{ERR_RATE_LIMITED}#3")
    );
    let sent = h.sent();
    assert_eq!(sent.iter().filter(|(m, _)| m == "POST").count(), MAX_ATTEMPTS as usize);
    assert_eq!(sent.iter().filter(|(_, u)| u.contains("/issues?")).count(), 3);
}
