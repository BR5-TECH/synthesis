//! The live turn and the pending permissions of a run (`GXD-graduation-
//! execution.md` GXD-FR-GBBC, GXD-FR-LTVQ, GXD-FR-PQRM, GXD-FR-DMEX,
//! GXD-FR-HWRK, GXD-FR-FAIZ; `GRD-graduation.md` GRD-FR-GGNZ, GRD-FR-AZER;
//! `GOB-graduation-observability.md` GOB-FR-APFX).

use super::*;
use crate::agent_protocols::{
    PermissionPolicy, Protocol, ProtocolBackendRecord, StageBinding, Stages, Transport,
};
use crate::implementation_agents::connected::ProtocolLaunchFailure;
use crate::implementation_agents::{PermissionAsk, PermissionOption, PermissionToolCall};

/// What the double saw while its turn ran.
#[derive(Default)]
struct Observed {
    during: Option<GraduationRun>,
    unknown_option: Option<String>,
    not_pending: Option<String>,
    answered: Option<GraduationRun>,
    chosen: Option<Option<String>>,
    had_desk: bool,
    had_steering: bool,
}

/// A dispatch that asks one permission, answers it through the command where
/// `answers` is true, and then ends the turn as a protocol turn that did not
/// reach its prompt. Where `answers` is false, the turn returns while the
/// request is still pending.
struct AskingDispatch {
    run_id: String,
    answers: bool,
    observed: Arc<Mutex<Observed>>,
}

impl crate::graduation::driver::scripted::TurnScript for AskingDispatch {
    fn probe_graduation_image<'a>(
        &'a self,
        _app: &'a tauri::AppHandle<Runtime>,
        _project_key: &'a str,
        _request: crate::implementation_agents::ToolCheck,
    ) -> crate::implementation_agents::ToolCheckFuture<'a> {
        Box::pin(async { probe_answer(Some(0), "1.17.0\n") })
    }

    fn dispatch_graduation_turn<'a>(
        &'a self,
        app: &'a tauri::AppHandle<Runtime>,
        _project_key: &'a str,
        request: AgentTurn,
    ) -> crate::implementation_agents::TurnFuture<'a> {
        Box::pin(async move {
            let mut observed = Observed {
                had_desk: request.author.permissions.is_some(),
                had_steering: request.author.steering.is_some(),
                ..Observed::default()
            };
            if let Some(desk) = request.author.permissions.clone() {
                let wait = desk.ask(PermissionAsk {
                    request_id: "perm-1".into(),
                    tool_call: PermissionToolCall {
                        title: "Run tests".into(),
                        kind: "execute".into(),
                        paths: vec!["src".into()],
                        command: Some("pnpm test".into()),
                    },
                    options: vec![
                        PermissionOption {
                            option_id: "allow".into(),
                            name: "Allow".into(),
                            kind: "allow_once".into(),
                        },
                        PermissionOption {
                            option_id: "reject".into(),
                            name: "Reject".into(),
                            kind: "reject_once".into(),
                        },
                    ],
                });
                observed.during = crate::graduation::load_run(app, &self.run_id).ok();
                if !self.answers {
                    *self.observed.lock().unwrap() = observed;
                    return Err(TurnFailure::from(
                        crate::tools::agent_exec::AgentExecutionError::ProtocolLaunchFailed(
                            ProtocolLaunchFailure { code: "unreachable".into(), message: None },
                        ),
                    ));
                }
                let answer = |request_id: &str, option_id: &str| {
                    crate::graduation::answer_graduation_permission(
                        app.clone(),
                        self.run_id.clone(),
                        request_id.to_string(),
                        option_id.to_string(),
                        Default::default(),
                    )
                };
                observed.unknown_option = answer("perm-1", "maybe").err();
                observed.not_pending = answer("perm-9", "allow").err();
                observed.answered = answer("perm-1", "allow").ok();
                observed.chosen = Some(wait.await);
            }
            *self.observed.lock().unwrap() = observed;
            Err(TurnFailure::from(
                crate::tools::agent_exec::AgentExecutionError::ProtocolLaunchFailed(
                    ProtocolLaunchFailure { code: "unreachable".into(), message: None },
                ),
            ))
        })
    }
}

/// A stream run whose `work` stage runs on an ACP backend.
pub(super) fn protocol_run(fx: &Fixture) -> GraduationRun {
    let store = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
    store
        .save_protocol_registry(vec![ProtocolBackendRecord {
            id: "pab-1".into(),
            name: "Gemini coder".into(),
            protocol: Protocol::Acp,
            transport: Transport::AcpWebsocket,
            url: Some("wss://agent.example/acp".into()),
            permission_policy: PermissionPolicy::AskAuthor,
            verified_at: Some("2026-12-18T10:00:00Z".into()),
            stages: Stages { work: Some(StageBinding { skill_id: None }), review: None },
            ..ProtocolBackendRecord::default()
        }])
        .expect("registry");
    store
        .save_agentic_stage_override(&fx.project_key(), "work", Some("protocol:pab-1"))
        .expect("override");
    let stream = fx.stream("editor");
    fx.enqueue(&stream, "Write the panel.")
}

fn drive_asking(
    fx: &Fixture,
    run: &GraduationRun,
    answers: bool,
) -> (GraduationRun, Arc<Mutex<Observed>>) {
    let observed = Arc::new(Mutex::new(Observed::default()));
    let dispatch =
        Arc::new(AskingDispatch { run_id: run.id.clone(), answers, observed: observed.clone() });
    crate::graduation::driver::drive_for_test(
        &fx.app,
        &run.id,
        &run.queue_key(),
        dispatch as Arc<dyn crate::graduation::driver::GraduationDispatch<Runtime>>,
    );
    (fx.reload(&run.id), observed)
}

// GXD-FR-GBBC, GXD-FR-LTVQ, GXD-FR-PQRM, GXD-FR-DMEX, GOB-FR-APFX: the turn
// gets the run's permission desk. While it runs, the run holds its live turn
// on the protocol backend; a permission request is a pending permission on
// the run, and the run waits at its stage. The answer command refuses an
// option the request does not offer and a request that is not pending, and
// answers the request with the chosen option.
#[test]
fn a_permission_waits_on_the_run_until_the_author_answers() {
    let fx = Fixture::new();
    let run = protocol_run(&fx);
    let (driven, observed) = drive_asking(&fx, &run, true);
    let observed = observed.lock().unwrap();
    assert!(observed.had_desk, "GXD-FR-GBBC: the run's permission desk");
    assert!(observed.had_steering, "GXD-FR-GBBC: the run's steering inbox");

    let during = observed.during.as_ref().expect("the run read during the turn");
    let live = during.live_turn.as_ref().expect("GXD-FR-LTVQ: a live turn");
    assert_eq!(live.turn_kind, "work");
    assert!(live.steerable);
    assert_eq!(
        live.backend,
        crate::implementation_agents::AgentIdentity::Protocol {
            backend_id: "pab-1".into(),
            name: "Gemini coder".into(),
            protocol: "acp".into(),
            transport: "acp_websocket".into(),
        }
    );
    // GXD-FR-CFSM: the dispatch of the work turn writes its backend on the run,
    // and the run holds it after the turn returns.
    assert_eq!(during.work_backend.as_ref(), Some(&live.backend));
    assert_eq!(driven.work_backend.as_ref(), Some(&live.backend));
    assert!(driven.live_turn.is_none());
    assert_eq!(during.pending_permissions.len(), 1);
    let pending = &during.pending_permissions[0];
    assert_eq!((pending.id.as_str(), pending.title.as_str()), ("perm-1", "Run tests"));
    assert_eq!(pending.kind, "execute");
    assert_eq!(pending.paths, ["src"]);
    assert_eq!(pending.command.as_deref(), Some("pnpm test"));
    assert_eq!(pending.options.len(), 2);
    assert_eq!(during.observability.stage_condition, GraduationStageCondition::Waiting);

    assert_eq!(observed.unknown_option.as_deref(), Some("unknown_option"));
    assert_eq!(observed.not_pending.as_deref(), Some("permission_not_pending"));
    let answered = observed.answered.as_ref().expect("the answer is accepted");
    assert!(answered.pending_permissions.is_empty());
    assert_eq!(answered.observability.stage_condition, GraduationStageCondition::Active);
    assert_eq!(observed.chosen, Some(Some("allow".to_string())));
}

// GXD-FR-FAIZ, GXD-FR-LTVQ, GXD-FR-HWRK, GXD-FR-DMEX, GRD-FR-AZER: a
// protocol turn that fails before its first prompt rests the run
// `interrupted` with `launch_failed`, a detail that names the cause and its
// correction, and no live turn. The turn returns while its permission request
// is still pending: the rested run holds no pending permission, and a later
// answer is `permission_not_pending`.
#[test]
fn a_protocol_launch_failure_interrupts_the_run_with_its_cause() {
    let fx = Fixture::new();
    let run = protocol_run(&fx);
    let (rested, observed) = drive_asking(&fx, &run, false);
    let during = observed.lock().unwrap().during.clone().expect("the run read during the turn");
    assert_eq!(during.pending_permissions.len(), 1, "the request was pending in the turn");
    let late = crate::graduation::answer_graduation_permission(
        fx.app.clone(),
        run.id.clone(),
        "perm-1".into(),
        "allow".into(),
        Default::default(),
    );
    assert_eq!(late.unwrap_err(), "permission_not_pending");
    assert_eq!(rested.state, GraduationRunState::Interrupted);
    let interruption = rested.interruption.as_ref().expect("an interruption");
    assert_eq!(interruption.reason, GraduationInterruptionReason::LaunchFailed);
    assert!(interruption.detail.contains("could not be reached"), "{}", interruption.detail);
    assert!(interruption.detail.contains("Continue"));
    assert!(rested.live_turn.is_none());
    assert!(rested.pending_permissions.is_empty());
    assert!(rested.steering.is_empty());
}

// GRD-FR-GGNZ: a stored run without the three fields reads an empty steering
// log, no live turn, and no pending permission; every run read returns them.
#[test]
fn a_stored_run_without_the_live_fields_reads_them_empty() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let read = fx.reload(&run.id);
    assert!(read.steering.is_empty() && read.live_turn.is_none());
    assert!(read.pending_permissions.is_empty());
    let json = serde_json::to_value(&read).expect("json");
    assert_eq!(json["steering"], serde_json::json!([]));
    assert_eq!(json["pendingPermissions"], serde_json::json!([]));
    assert!(json["liveTurn"].is_null());
}

// GXD-FR-DMEX: a run with no live turn has no pending permission to answer.
#[test]
fn an_answer_to_a_run_with_no_live_turn_is_refused() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let refused = crate::graduation::answer_graduation_permission(
        fx.app.clone(),
        run.id.clone(),
        "perm-1".into(),
        "allow".into(),
        Default::default(),
    );
    assert_eq!(refused.unwrap_err(), "permission_not_pending");
    let unknown = crate::graduation::answer_graduation_permission(
        fx.app.clone(),
        "no-such-run".into(),
        "perm-1".into(),
        "allow".into(),
        Default::default(),
    );
    assert_eq!(unknown.unwrap_err(), "run_not_found");
}
