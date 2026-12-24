//! The life of a pending permission (`GXD-graduation-execution.md`
//! GXD-FR-PQRM, GXD-FR-DMEX, GXD-FR-HWRK): the answers the command refuses,
//! and the end of a permission when its turn returns or its run is paused.
//! It also holds the dispatch double that the steering durability tests use.

use std::collections::VecDeque;

use futures_util::FutureExt;
use tauri::Listener;

use super::live_permissions::protocol_run;
use super::*;
use crate::implementation_agents::connected::ProtocolLaunchFailure;
use crate::implementation_agents::{PermissionAsk, PermissionOption, PermissionToolCall};

/// What a hook does inside one turn, before the turn answers.
pub(super) type Hook = Box<dyn FnOnce(&tauri::AppHandle<Runtime>, &AgentTurn) + Send>;

/// A dispatch that runs one hook for each turn. The turn then answers as the
/// scripted seam answers it, or, where no script is given, as a protocol
/// turn that did not reach its prompt.
pub(super) struct HookDispatch {
    pub(super) inner: Option<Arc<ScriptedDispatch>>,
    pub(super) hooks: Mutex<VecDeque<Hook>>,
}

impl HookDispatch {
    pub(super) fn new(inner: Option<Arc<ScriptedDispatch>>, hooks: Vec<Hook>) -> Arc<Self> {
        Arc::new(HookDispatch { inner, hooks: Mutex::new(hooks.into()) })
    }

    /// Drive the run to rest and read it back.
    pub(super) fn drive(self: Arc<Self>, fx: &Fixture, run: &GraduationRun) -> GraduationRun {
        crate::graduation::driver::drive_for_test(
            &fx.app,
            &run.id,
            &run.queue_key(),
            self as Arc<dyn crate::graduation::driver::GraduationDispatch<Runtime>>,
        );
        fx.reload(&run.id)
    }
}

impl crate::graduation::driver::scripted::TurnScript for HookDispatch {
    fn probe_graduation_image<'a>(
        &'a self,
        app: &'a tauri::AppHandle<Runtime>,
        project_key: &'a str,
        request: crate::implementation_agents::ToolCheck,
    ) -> crate::implementation_agents::ToolCheckFuture<'a> {
        match &self.inner {
            Some(inner) => inner.probe_graduation_image(app, project_key, request),
            None => Box::pin(async { probe_answer(Some(0), "1.17.0\n") }),
        }
    }

    fn dispatch_graduation_turn<'a>(
        &'a self,
        app: &'a tauri::AppHandle<Runtime>,
        project_key: &'a str,
        request: AgentTurn,
    ) -> crate::implementation_agents::TurnFuture<'a> {
        if let Some(hook) = self.hooks.lock().unwrap().pop_front() {
            hook(app, &request);
        }
        match &self.inner {
            Some(inner) => inner.dispatch_graduation_turn(app, project_key, request),
            None => Box::pin(async {
                Err(TurnFailure::from(
                    crate::tools::agent_exec::AgentExecutionError::ProtocolLaunchFailed(
                        ProtocolLaunchFailure { code: "unreachable".into(), message: None },
                    ),
                ))
            }),
        }
    }
}

/// One permission request with the options `allow` and `reject`.
pub(super) fn permission_ask(request_id: &str) -> PermissionAsk {
    let option = |id: &str, kind: &str| PermissionOption {
        option_id: id.into(),
        name: id.into(),
        kind: kind.into(),
    };
    PermissionAsk {
        request_id: request_id.into(),
        tool_call: PermissionToolCall {
            title: "Run tests".into(),
            kind: "execute".into(),
            paths: vec!["src".into()],
            command: Some("pnpm test".into()),
        },
        options: vec![option("allow", "allow_once"), option("reject", "reject_once")],
    }
}

pub(super) fn answer(
    app: &tauri::AppHandle<Runtime>,
    run_id: &str,
    request_id: &str,
    option_id: &str,
) -> Result<GraduationRun, String> {
    crate::graduation::answer_graduation_permission(
        app.clone(),
        run_id.to_string(),
        request_id.to_string(),
        option_id.to_string(),
        Default::default(),
    )
}

/// The count of `graduation-run-changed` events of `run_id`.
fn run_events(fx: &Fixture, run_id: &str) -> Arc<Mutex<usize>> {
    let count = Arc::new(Mutex::new(0));
    let (sink, run_id) = (count.clone(), run_id.to_string());
    fx.app.listen(crate::graduation::GRADUATION_RUN_CHANGED, move |event| {
        let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
        if payload["runId"] == run_id.as_str() {
            *sink.lock().unwrap() += 1;
        }
    });
    count
}

/// What the hooks saw.
#[derive(Default)]
struct Observed {
    refusals: Vec<String>,
    record_unchanged: bool,
    events_unchanged: bool,
    still_pending: usize,
    twice: Option<String>,
    chosen: Option<Option<String>>,
    after_pause: Vec<PendingPermission>,
    late_answer: Option<String>,
}

// GXD-FR-DMEX: a refused answer (`unknown_option`, `permission_not_pending`)
// records nothing: the stored record does not change, no run event goes out,
// and the request stays pending. A second answer to an answered request is
// `permission_not_pending`, and the turn gets the first answer alone.
#[test]
fn a_refused_or_second_answer_records_nothing() {
    let fx = Fixture::new();
    let run = protocol_run(&fx);
    let events = run_events(&fx, &run.id);
    let record = crate::graduation::store_base(&fx.app).expect("a store root").record(&run.id);
    let observed = Arc::new(Mutex::new(Observed::default()));
    let (seen, run_id) = (observed.clone(), run.id.clone());
    let work: Hook = Box::new(move |app, request| {
        let desk = request.author.permissions.clone().expect("GXD-FR-GBBC: the permission desk");
        let wait = desk.ask(permission_ask("perm-1"));
        let mut o = seen.lock().unwrap();
        let stored = std::fs::read(&record).expect("the record");
        let before = *events.lock().unwrap();
        o.refusals.extend(answer(app, &run_id, "perm-1", "maybe").err());
        o.refusals.extend(answer(app, &run_id, "perm-9", "allow").err());
        o.record_unchanged = std::fs::read(&record).expect("the record") == stored;
        o.events_unchanged = *events.lock().unwrap() == before;
        o.still_pending =
            crate::graduation::load_run(app, &run_id).unwrap().pending_permissions.len();
        answer(app, &run_id, "perm-1", "allow").expect("the first answer");
        o.twice = answer(app, &run_id, "perm-1", "reject").err();
        o.chosen = wait.now_or_never();
    });
    let rested = HookDispatch::new(None, vec![work]).drive(&fx, &run);
    let o = observed.lock().unwrap();
    assert_eq!(o.refusals, ["unknown_option", "permission_not_pending"]);
    assert!(o.record_unchanged, "a refusal writes nothing");
    assert!(o.events_unchanged, "a refusal emits no event");
    assert_eq!(o.still_pending, 1, "the request stays pending");
    assert_eq!(o.twice.as_deref(), Some("permission_not_pending"));
    assert_eq!(o.chosen, Some(Some("allow".to_string())), "the first answer alone");
    assert!(rested.pending_permissions.is_empty());
}

// GXD-FR-HWRK, GXD-FR-PQRM: a pause cancels the turn's pending permissions.
// The wait of the turn ends with no answer, which the executor sends to the
// agent as `cancelled` (EAP-FR-CBQE). No pending permission remains, on the
// paused run or after it rests, and a later answer is
// `permission_not_pending`.
#[test]
fn a_pause_cancels_the_pending_permissions() {
    let fx = Fixture::new();
    let run = protocol_run(&fx);
    let observed = Arc::new(Mutex::new(Observed::default()));
    let (seen, run_id) = (observed.clone(), run.id.clone());
    let work: Hook = Box::new(move |app, request| {
        let desk = request.author.permissions.clone().expect("GXD-FR-GBBC: the permission desk");
        let wait = desk.ask(permission_ask("perm-1"));
        let pending = crate::graduation::load_run(app, &run_id).unwrap().pending_permissions;
        assert_eq!(pending.len(), 1, "GXD-FR-PQRM: the request is pending");
        crate::graduation::pause_graduation_run(app.clone(), run_id.clone(), Default::default())
            .expect("paused");
        let mut o = seen.lock().unwrap();
        o.chosen = wait.now_or_never();
        o.after_pause = crate::graduation::load_run(app, &run_id).unwrap().pending_permissions;
        o.late_answer = answer(app, &run_id, "perm-1", "allow").err();
    });
    let inner = ScriptedDispatch::new(vec![Turn::work()]);
    let rested = HookDispatch::new(Some(inner), vec![work]).drive(&fx, &run);
    let o = observed.lock().unwrap();
    assert_eq!(o.chosen, Some(None), "the wait ends with no answer: `cancelled`");
    assert!(o.after_pause.is_empty());
    assert_eq!(o.late_answer.as_deref(), Some("permission_not_pending"));
    assert_eq!(rested.state, GraduationRunState::Interrupted);
    assert!(rested.pending_permissions.is_empty());
    assert_eq!(answer(&fx.app, &run.id, "perm-1", "allow").unwrap_err(), "permission_not_pending");
}
