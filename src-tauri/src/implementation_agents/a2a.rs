//! The A2A adapter of the implementation agent port
//! (`EAA-execute-a2a-agent.md`): one turn of a remote agent through the
//! Agent2Agent protocol, version 1.0, over its JSON-RPC binding with
//! streaming.
//!
//! The remote agent cannot see the working copy, so every turn moves its code
//! through the git branch exchange (EAA-FR-OCTN). It has no local place, so
//! nothing here looks for an image, a container runtime, or a machine
//! (IMA-FR-MDUA).
//!
//! Steering (EAA-FR-EJYQ, EAA-FR-RYPM) reads the inbox of the turn: an
//! `interrupt` message cancels the live task, an `after_step` message waits
//! for `TASK_STATE_COMPLETED`, and each one opens a new task in the same
//! `contextId` (`steer`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::connected::{
    checked_document, launch_failed, log_refusal, resume_of, ConnectedTurnError,
};
use super::{
    execution_directory, AgentIdentity, AgentRole, AgentTurn, ImplementationAgent, ProcessOutcome,
    StartStep, SteeringWay, TurnFailure, TurnFuture, TurnReport,
};
use crate::agent_protocols::resolve_protocol_backend_launch;
use crate::ai_shared::SecretStore;
use crate::fs::FsAccess;
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};
use crate::protocol_exec::a2a::A2aEndpoint;

mod message;
mod outcome;
mod steer;
mod turn;
mod view;

/// EAA-FR-CKRV: the transport id of every record.
const TRANSPORT: &str = "a2a_jsonrpc";

/// EAA-FR-DHKT: the vendor of a backend's sessions.
fn vendor_of(backend_id: &str) -> String {
    format!("a2a:{backend_id}")
}

/// EAA-FR-CKRV: whether a protocol version has the major version 1.
fn major_is_one(version: &str) -> bool {
    version.trim().split('.').next().is_some_and(|major| major.trim() == "1")
}

/// What an A2A turn runs through. Production uses the vault; a test names its
/// own secrets and shorter waits.
pub struct A2aCollaborators {
    pub secrets: Arc<dyn SecretStore>,
    /// EAA-FR-TXOD: how long one call, or the opening of its stream, may take.
    pub request_limit: Duration,
    /// EAA-FR-ZGLC: the waits before each `SubscribeToTask`.
    pub resubscribe_delays: Vec<Duration>,
    /// EAA-FR-UJOB: how long the answer to `CancelTask` may take.
    pub cancel_grace: Duration,
}

impl Default for A2aCollaborators {
    fn default() -> Self {
        A2aCollaborators {
            secrets: crate::agent_protocols::vault_secrets(),
            request_limit: Duration::from_secs(30),
            resubscribe_delays: vec![
                Duration::from_secs(1),
                Duration::from_secs(2),
                Duration::from_secs(4),
            ],
            cancel_grace: Duration::from_secs(5),
        }
    }
}

/// What one turn resolves against.
pub struct A2aContext<'a> {
    pub store: &'a GlobalSettingsStore,
    pub fs: &'a FsAccess,
    pub collaborators: &'a A2aCollaborators,
}

/// EAA-FR-CKRV, EAA-FR-NPGZ: the checks of a turn that need no connection,
/// then the turn.
pub async fn run_a2a_turn<S>(
    sink: &S,
    context: A2aContext<'_>,
    backend_id: &str,
    turn: AgentTurn,
) -> Result<TurnReport, ConnectedTurnError>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let started = Instant::now();
    let A2aContext { store, fs, collaborators } = context;
    checked_document(&turn)?;
    let launch = resolve_protocol_backend_launch(store, collaborators.secrets.as_ref(), backend_id)
        .map_err(|code| launch_failed(code, None))?;
    // EAA-FR-CKRV: the interface of the stored card.
    let Some(card) = launch.record.card.clone() else {
        return Err(launch_failed(crate::agent_protocols::ERR_NOT_VERIFIED, None));
    };
    if !major_is_one(&card.interface.protocol_version) {
        return Err(launch_failed("protocol_version_unsupported", None));
    }
    // EAA-FR-NPGZ: the skill the stage binding names.
    let skill_id = launch
        .record
        .stages
        .get(turn.kind.role().as_str())
        .and_then(|binding| binding.skill_id.clone());
    let directory = execution_directory(fs, &turn.workspace.directory)
        .map_err(ConnectedTurnError::ExecutionDirectoryInvalid)?;

    // EAC-FR-WLOC: a session of another vendor is not resumed here.
    let Ok(resume) = resume_of(&turn, &vendor_of(&launch.record.id)) else {
        logging::log_info(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "a2a resume refused before connect",
            log_fields! {
                "backend_id" => launch.record.id.as_str(),
                "transport" => TRANSPORT,
                "task_id" => "",
                "state" => "",
                "outcome" => "resume_unavailable",
            },
        );
        return Ok(TurnReport::resume_unavailable(started));
    };
    if turn.cancellation.is_cancelled() {
        return Ok(TurnReport::ended(ProcessOutcome::Cancelled, started));
    }
    let plan = turn::A2aPlan {
        backend_id: launch.record.id.clone(),
        backend_name: launch.record.name.clone(),
        endpoint: A2aEndpoint {
            url: card.interface.url.clone(),
            tenant: card.interface.tenant.clone().filter(|t| !t.is_empty()),
            bearer: launch.bearer,
        },
        skill_id,
        directory,
        resume,
        started,
    };
    turn::run(sink, collaborators, turn, plan).await
}

/// The production adapter of one backend.
pub struct A2aAgent<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub project_key: String,
    pub backend_id: String,
    pub identity: AgentIdentity,
}

impl<R: tauri::Runtime> ImplementationAgent for A2aAgent<R> {
    fn identity(&self) -> AgentIdentity {
        self.identity.clone()
    }

    fn steering(&self) -> SteeringWay {
        SteeringWay::Prompt
    }

    fn check_start(&self, role: AgentRole, step: StartStep) -> Result<(), String> {
        super::connected::check_start(&self.app, &self.project_key, role, &self.backend_id, step)
    }

    /// EAA-FR-OCTN.
    fn reads_pushed_code(&self) -> bool {
        true
    }

    fn run_turn(&self, turn: AgentTurn) -> TurnFuture<'_> {
        Box::pin(async move {
            let started = Instant::now();
            let collaborators = A2aCollaborators::default();
            let result = async {
                let (store, fs) = super::connected::stores(&self.app)?;
                let context = A2aContext { store: &store, fs: &fs, collaborators: &collaborators };
                run_a2a_turn(&self.app, context, &self.backend_id, turn)
                    .await
                    .map_err(TurnFailure::from)
            }
            .await;
            if let Err(error) = &result {
                log_refusal(&self.app, error, started);
            }
            result
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAA-FR-CKRV: a protocol version whose major version is 1.
    #[test]
    fn only_major_version_one_is_spoken() {
        assert!(major_is_one("1.0"));
        assert!(major_is_one("1"));
        assert!(major_is_one(" 1.2 "));
        assert!(!major_is_one("0.3.0"));
        assert!(!major_is_one("2.0"));
        assert_eq!(vendor_of("b1"), "a2a:b1");
    }
}
