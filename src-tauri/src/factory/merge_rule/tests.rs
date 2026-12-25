//! The tests of the merge rule (`FMR-factory-merge-rule.md`): the state of a
//! pull request from a run record, and the merges of the author and of the rule
//! with a fake seam.

use super::finding::finding_of;
use super::model::{
    MergeColor, MergeFinding, MergeReason as R, MergeRefusal, MergedBy, ReasonLine,
};
use super::ops::{merge_item_impl, merge_when_green_impl, set_rule_impl};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::hld::ChangeRequestRef;
use crate::factory::orchestrator::model::{AutonomyScope, ItemStatus, PauseReason};
use crate::factory::orchestrator::ops_control::{get_state_impl, pause_impl, resume_impl};
use crate::factory::orchestrator::ops_items::{approve_impl, link_change_request_impl};
use crate::factory::orchestrator::recompute::recompute_impl;
use crate::factory::orchestrator::start::start_factory_runs_impl;
use crate::factory::orchestrator::store::{home, load};
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
use crate::graduation::{
    AssistAttempt, AssistMode, BehaviorCheck, BehaviorState, FailedCheck, GraduationRun,
    GraduationRunState, PassRecord, PullRequestRead, PullRequestState, ReviewOutcome,
    RunPullRequest,
};
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::MergeRule;

fn pull_request(state: PullRequestState) -> RunPullRequest {
    RunPullRequest {
        number: 7,
        url: "https://github.com/acme/widgets/pull/7".into(),
        state,
        head: "factory-t1".into(),
        base: "main".into(),
        created_at: "2026-12-01T09:00:00Z".into(),
        state_checked_at: "2026-12-01T09:00:00Z".into(),
    }
}

fn pass(verdict: ReviewOutcome) -> PassRecord {
    let at = "2026-12-01T09:00:00Z";
    serde_json::from_value(serde_json::json!({
        "pass": 1, "status": "passed", "task": "", "verdict": verdict, "startedAt": at,
    }))
    .unwrap()
}

/// A run whose pull request passes each check of FMR-FR-XANN.
fn green() -> GraduationRun {
    let mut run = GraduationRun::new_for_test("g1", "d1", "2026-12-01T09:00:00Z");
    run.pull_request = Some(pull_request(PullRequestState::Open));
    run.observability.passes = vec![pass(ReviewOutcome::Ready)];
    run.pushed_head = Some("h1".into());
    let assist = run.assist.get_or_insert_default();
    assist.read = Some(PullRequestRead {
        head_sha: "h1".into(),
        mergeable: Some(true),
        merge_state: "clean".into(),
        check_count: 3,
        ..Default::default()
    });
    run
}

fn read(run: &mut GraduationRun) -> &mut PullRequestRead {
    run.assist.as_mut().unwrap().read.as_mut().unwrap()
}

fn failed(name: &str) -> Vec<FailedCheck> {
    vec![FailedCheck { name: name.into(), ..Default::default() }]
}

// FMR-FR-XANN, FMR-FR-RXVB, FMR-FR-FKHC, FMR-FR-SBHQ: green needs each fact. Each
// other fact gives its reason, and an unknown one is never a pass.
#[test]
fn each_fact_that_is_missing_or_wrong_is_a_reason() {
    use MergeColor::{Green, NotGreen, Pending};
    type Change = fn(&mut GraduationRun);
    let cases: Vec<(&str, Change, MergeColor, Vec<R>)> = vec![
        ("each check passes", |_| {}, Green, vec![]),
        (
            "a check that is not required",
            |r| read(r).merge_state = "unstable".into(),
            Green,
            vec![],
        ),
        ("no pull request", |r| r.pull_request = None, NotGreen, vec![R::NoPullRequest]),
        (
            "a closed one",
            |r| r.pull_request = Some(pull_request(PullRequestState::Closed)),
            NotGreen,
            vec![R::PullRequestClosed],
        ),
        ("no verdict", |r| r.observability.passes.clear(), NotGreen, vec![R::ReviewNotReady]),
        (
            "a newer verdict asks for work",
            |r| r.observability.passes.push(pass(ReviewOutcome::Revise)),
            NotGreen,
            vec![R::ReviewNotReady],
        ),
        (
            "a behavior is not clear",
            |r| {
                r.behaviors = vec![BehaviorCheck {
                    behavior: "It sends an alert.".into(),
                    state: BehaviorState::NotClear,
                    note: None,
                }]
            },
            NotGreen,
            vec![R::BehaviorUnclear],
        ),
        (
            "no read yet",
            |r| r.assist.as_mut().unwrap().read = None,
            Pending,
            vec![R::MergeabilityUnknown],
        ),
        ("no check", |r| read(r).check_count = 0, NotGreen, vec![R::NoChecks]),
        ("a check runs", |r| read(r).pending_checks = true, Pending, vec![R::ChecksPending]),
        (
            "a block that the check explains",
            |r| {
                read(r).pending_checks = true;
                read(r).merge_state = "blocked".into();
            },
            Pending,
            vec![R::ChecksPending],
        ),
        (
            "a check failed",
            |r| read(r).failed_checks = failed("ci"),
            NotGreen,
            vec![R::CheckFailed],
        ),
        (
            "a check for the author",
            |r| read(r).author_checks = true,
            NotGreen,
            vec![R::CheckFailed],
        ),
        (
            "checks that GitHub hides",
            |r| {
                read(r).unreadable_checks = true;
                read(r).check_count = 0;
            },
            NotGreen,
            vec![R::ChecksUnreadable],
        ),
        ("a cut list", |r| read(r).checks_cut = true, NotGreen, vec![R::ChecksUnreadable]),
        (
            "a reviewer asks",
            |r| {
                read(r).changes_requested = true;
                read(r).merge_state = "blocked".into();
            },
            NotGreen,
            vec![R::ChangesRequested],
        ),
        ("a conflict", |r| read(r).mergeable = Some(false), NotGreen, vec![R::Conflict]),
        (
            "GitHub does not know",
            |r| read(r).mergeable = None,
            Pending,
            vec![R::MergeabilityUnknown],
        ),
        (
            "an unknown word",
            |r| read(r).merge_state = String::new(),
            Pending,
            vec![R::MergeabilityUnknown],
        ),
        ("behind", |r| read(r).behind = true, NotGreen, vec![R::BranchBehind]),
        (
            "a block with no other cause",
            |r| read(r).merge_state = "blocked".into(),
            NotGreen,
            vec![R::BlockedByGithub],
        ),
        ("a draft", |r| read(r).merge_state = "draft".into(), NotGreen, vec![R::BlockedByGithub]),
        ("a push of another", |r| read(r).head_sha = "h2".into(), NotGreen, vec![R::HeadMoved]),
        ("no known push", |r| r.pushed_head = None, NotGreen, vec![R::HeadMoved]),
    ];
    for (name, change, color, reasons) in cases {
        let mut run = green();
        change(&mut run);
        let state = finding_of(&run).state(MergeRule::Ask, None);
        let found: Vec<R> = state.reasons.iter().map(|r| r.code).collect();
        assert_eq!((state.state, found), (color, reasons), "{name}");
    }
}

// FMR-FR-RXVB: a cause is no work of the author while assisted work repairs it or
// can still start for it.
#[test]
fn assisted_work_repairs_before_the_author_is_asked() {
    let color = |change: &dyn Fn(&mut GraduationRun)| {
        let mut run = green();
        read(&mut run).failed_checks = failed("ci");
        let assist = run.assist.as_mut().unwrap();
        (assist.mode, assist.attempt_limit) = (AssistMode::On, 3);
        change(&mut run);
        finding_of(&run).state(MergeRule::Ask, None).state
    };
    assert_eq!(color(&|_| {}), MergeColor::Pending, "an attempt can start");
    let assist = |change: fn(&mut crate::graduation::RunAssist)| {
        color(&move |run| change(run.assist.as_mut().unwrap()))
    };
    assert_eq!(assist(|a| a.mode = AssistMode::Off), MergeColor::NotGreen);
    assert_eq!(assist(|a| a.attempts_used = 3), MergeColor::NotGreen);
    assert_eq!(assist(|a| a.handled_keys = vec!["check:h1:ci".into()]), MergeColor::NotGreen);
    let working = |a: &mut crate::graduation::RunAssist| {
        a.handled_keys = vec!["check:h1:ci".into()];
        a.attempt = Some(AssistAttempt {
            triggers: vec![crate::graduation::AssistTrigger {
                kind: crate::graduation::AssistTriggerKind::FailedCheck,
                key: "check:h1:ci".into(),
            }],
            ..Default::default()
        });
    };
    assert_eq!(assist(working), MergeColor::Pending, "an attempt works");
}

// FMR-FR-FQVU: a refusal counts for its head alone.
#[test]
fn a_refusal_of_github_counts_for_one_head() {
    let finding = finding_of(&green());
    let refusal = |head: &str| MergeRefusal { head: head.into(), message: Some("No.".into()) };
    let refused = finding.state(MergeRule::WhenGreen, Some(&refusal("h1")));
    assert_eq!(refused.state, MergeColor::NotGreen);
    assert_eq!(refused.reasons, [ReasonLine { code: R::MergeRefused, detail: Some("No.".into()) }]);
    assert_eq!(finding.state(MergeRule::Ask, Some(&refusal("h0"))).state, MergeColor::Green);
}

/// `t1` with a completed run `run-1`, whose pull request is open and green.
fn waiting(h: &Harness, fx: &FakeEffects) {
    let app = h.handle();
    let cr = ChangeRequestRef::Openspec { change: "c-t1".into() };
    link_change_request_impl(&app, &BUFFER, fx, "t1", cr).unwrap();
    for id in ["f1", "t1"] {
        let revision = get_state_impl(&app, &BUFFER, fx).unwrap().plan_revision;
        approve_impl(&app, &BUFFER, fx, id, &revision).unwrap();
    }
    start_factory_runs_impl(&app, &BUFFER, fx, vec!["t1".into()], vec![]).unwrap();
    fx.set_run("run-1", GraduationRunState::Waiting);
    let mut runs = fx.runs.lock().unwrap();
    let run = runs.get_mut("run-1").unwrap();
    run.pull_request = Some(pull_request(PullRequestState::Open));
    run.merge = MergeFinding { head: Some("h1".into()), reasons: Vec::new() };
}

fn merges(fx: &FakeEffects) -> Vec<String> {
    fx.calls().into_iter().filter(|c| c.starts_with("merge ")).collect()
}

fn by_rule(h: &Harness, fx: &FakeEffects) -> Vec<String> {
    merge_when_green_impl(&h.handle(), &BUFFER, fx, &["run-1".to_string()])
}

fn rule(h: &Harness, fx: &FakeEffects, scope: AutonomyScope, rule: Option<MergeRule>) {
    set_rule_impl(&h.handle(), &BUFFER, fx, scope, rule).unwrap();
}

fn of_feature() -> AutonomyScope {
    AutonomyScope::Item { item_id: "f1".into() }
}

fn status(h: &Harness, fx: &FakeEffects) -> ItemStatus {
    let state = get_state_impl(&h.handle(), &BUFFER, fx).unwrap();
    state.items.iter().find(|i| i.item_id == "t1").unwrap().status
}

fn record(h: &Harness) -> super::model::MergeRecord {
    let state = load(&home(&h.handle()).unwrap()).unwrap();
    state.task("t1").unwrap().merged_by.clone().unwrap()
}

// FMR-FR-LXII, FMR-FR-FZHU, FMR-FR-NSTX, FMR-FR-PLFL, FMR-FR-HXTN, FMR-FR-LFBJ:
// the rule of the feature or of the project decides at the merge, and only for a
// run that the watch read now.
#[test]
fn the_rule_merges_a_green_pull_request_after_a_read() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    waiting(&h, &fx);
    assert!(by_rule(&h, &fx).is_empty(), "the project asks");
    rule(&h, &fx, AutonomyScope::Project, Some(MergeRule::WhenGreen));
    rule(&h, &fx, of_feature(), Some(MergeRule::Ask));
    assert!(by_rule(&h, &fx).is_empty(), "the feature asks");
    rule(&h, &fx, of_feature(), None);
    let none = merge_when_green_impl(&h.handle(), &BUFFER, &fx, &["run-9".to_string()]);
    assert!(none.is_empty(), "no read of this run since the start");
    let because = |reasons: Vec<R>| {
        let lines = reasons.into_iter().map(|code| ReasonLine { code, detail: None }).collect();
        fx.runs.lock().unwrap().get_mut("run-1").unwrap().merge.reasons = lines;
    };
    for reason in [R::CheckFailed, R::ChecksPending] {
        because(vec![reason]);
        assert!(by_rule(&h, &fx).is_empty(), "{reason:?} is not green");
    }
    because(vec![]);
    assert!(merges(&fx).is_empty());
    assert_eq!(by_rule(&h, &fx), ["t1"]);
    assert_eq!(merges(&fx), ["merge run-1 at h1"]);
    assert_eq!(status(&h, &fx), ItemStatus::Merged);
    let kept = record(&h);
    assert_eq!((kept.by, kept.head.as_str()), (MergedBy::Rule, "h1"));
    recompute_impl(&h.handle(), &BUFFER, &fx);
    assert!(by_rule(&h, &fx).is_empty(), "a merged item is not merged again");
}

// FMR-FR-NSTX: the pause of the author stops the rule, and the cost gate does not.
#[test]
fn a_pause_stops_the_rule_and_the_cost_gate_does_not() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    waiting(&h, &fx);
    rule(&h, &fx, AutonomyScope::Project, Some(MergeRule::WhenGreen));
    for reason in [PauseReason::Author, PauseReason::Agent, PauseReason::Failure] {
        pause_impl(&h.handle(), &BUFFER, &fx, reason).unwrap();
        assert!(by_rule(&h, &fx).is_empty(), "{reason:?}");
        resume_impl(&h.handle(), &BUFFER, &fx).unwrap();
    }
    pause_impl(&h.handle(), &BUFFER, &fx, PauseReason::CostGate).unwrap();
    assert_eq!(by_rule(&h, &fx), ["t1"]);
}

// FMR-FR-FQVU, FMR-FR-VQLT: one automatic merge for one head that GitHub
// answered. A new head, and a request with no answer about the merge, also
// because the application ended, can go again.
#[test]
fn a_refused_head_is_not_sent_again() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    waiting(&h, &fx);
    rule(&h, &fx, AutonomyScope::Project, Some(MergeRule::WhenGreen));
    let refuse = |wire: &str| *fx.refuse_merge.lock().unwrap() = Some(wire.to_string());
    refuse("github_unreachable");
    assert!(by_rule(&h, &fx).is_empty());
    refuse("merge_refused: Required review is missing");
    assert!(by_rule(&h, &fx).is_empty() && by_rule(&h, &fx).is_empty());
    assert_eq!(merges(&fx).len(), 2, "the refused head went once");
    let state = get_state_impl(&h.handle(), &BUFFER, &fx).unwrap();
    let merge = state.items.iter().find(|i| i.item_id == "t1").unwrap().merge.clone().unwrap();
    assert_eq!(merge.reasons[0].detail.as_deref(), Some("Required review is missing"));
    fx.runs.lock().unwrap().get_mut("run-1").unwrap().merge.head = Some("h2".into());
    *fx.refuse_merge.lock().unwrap() = None;
    assert_eq!(by_rule(&h, &fx), ["t1"]);
}

// FMR-FR-QHIS, FMR-FR-HXTN: the author merges whatever the rule is, for the head
// and the reasons that the page showed.
#[test]
fn the_author_merges_what_the_page_showed() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let merge =
        |head: &str, accept: Vec<R>| merge_item_impl(&app, &BUFFER, &fx, "t1", head, accept);
    assert_eq!(merge("h1", vec![]).unwrap_err().code, "not_approved");
    waiting(&h, &fx);
    fx.runs.lock().unwrap().get_mut("run-1").unwrap().merge.reasons = vec![
        ReasonLine { code: R::NoChecks, detail: None },
        ReasonLine { code: R::BehaviorUnclear, detail: Some("1".into()) },
    ];
    assert_eq!(merge("h0", vec![]).unwrap_err().code, "head_moved");
    let refused = merge("h1", vec![R::NoChecks]).unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.key.as_deref()),
        ("not_green", Some("behavior_unclear"))
    );
    assert!(merges(&fx).is_empty(), "a refusal sends nothing");
    let item = merge("h1", vec![R::NoChecks, R::BehaviorUnclear]).unwrap();
    assert_eq!((item.status, item.merged_by), (ItemStatus::Merged, Some(MergedBy::Author)));
    assert_eq!(record(&h).accepted, [R::NoChecks, R::BehaviorUnclear]);
}

// FMR-FR-FJRP: only a feature has its own rule.
#[test]
fn only_a_feature_has_its_own_rule() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    for (id, code) in [("t1", "not_a_feature"), ("m1", "not_a_feature"), ("zz", "unknown_item")] {
        let scope = AutonomyScope::Item { item_id: id.into() };
        let refused = set_rule_impl(&h.handle(), &BUFFER, &fx, scope, Some(MergeRule::Ask));
        assert_eq!(refused.unwrap_err().code, code, "{id}");
    }
}
