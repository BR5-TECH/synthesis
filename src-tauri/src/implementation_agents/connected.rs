//! What the adapters of a connected agent share: an agent that Synthesis holds
//! a protocol connection with (`IMA-implementation-agents.md` IMA-FR-KWVB).

use std::sync::Arc;
use std::time::Instant;

use tauri::Manager as _;

use super::live_turn::SteeringWait;
use super::protocol::{LimitName, SessionRef, TaskInvalid};
use super::{
    failure_text, AgentTurn, DirectoryProblem, DurableOutputFailure, ExchangeFailure,
    ProcessOutcome, TurnFailure, TurnReport,
};
use crate::fs::FsAccess;
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

mod answer;
pub(super) mod emit;
pub(super) mod exchange;
mod start_check;
pub(super) mod stop;

pub(super) use super::protocol::read_answer;
pub(super) use answer::{retryable_failure, AUTH_REQUIRED_FAILURE};
pub(super) use start_check::check_start;
pub use start_check::{
    ERR_BACKEND_NOT_VERIFIED, ERR_EXCHANGE_NO_REMOTE, ERR_EXCHANGE_NO_TOKEN, ERR_IMAGE_EMPTY,
    ERR_STAGE_NOT_SERVED,
};
use stop::{Stop, StopCause};

/// EAP-FR-ELSH: why a turn did not reach its first prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtocolLaunchFailure {
    /// `unreachable`, `rejected`, `tls_untrusted`, `timed_out`,
    /// `image_unavailable`, `protocol_error`, `protocol_version_unsupported`,
    /// or the code of PAB-FR-OGPT where the backend did not resolve.
    pub code: String,
    /// The runtime's message of an `image_unavailable`, on one line. Never a
    /// URL, a header, or a secret.
    pub message: Option<String>,
}

/// Why a turn of a connected agent gave no report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectedTurnError {
    TaskInvalid(TaskInvalid),
    RequestTooLarge(LimitName),
    ExecutionDirectoryInvalid(DirectoryProblem),
    /// EAP-FR-ELSH / EAP-FR-UTRW: the agent was not reached before the first
    /// prompt.
    ProtocolLaunchFailed(ProtocolLaunchFailure),
    /// GBX-FR-BFVX: the agent ran, and nothing of its work reached the
    /// execution directory.
    ExchangeFailed(ExchangeFailure),
    /// EAC-FR-ZVRP.
    DurableOutputFailed(DurableOutputFailure),
    /// EAP-FR-KGSE: the local place of an agent that has one.
    PlaceFailed(Box<TurnFailure>),
}

impl ConnectedTurnError {
    /// A stable token for a log field.
    pub(super) fn kind(&self) -> &str {
        match self {
            ConnectedTurnError::TaskInvalid(_) => "task_invalid",
            ConnectedTurnError::RequestTooLarge(_) => "request_too_large",
            ConnectedTurnError::ExecutionDirectoryInvalid(_) => "execution_directory_invalid",
            ConnectedTurnError::ProtocolLaunchFailed(_) => "protocol_launch_failed",
            ConnectedTurnError::ExchangeFailed(_) => "exchange_failed",
            ConnectedTurnError::DurableOutputFailed(_) => "durable_output_failed",
            ConnectedTurnError::PlaceFailed(failure) => &failure.code,
        }
    }
}

impl From<ProtocolLaunchFailure> for ConnectedTurnError {
    fn from(failure: ProtocolLaunchFailure) -> Self {
        ConnectedTurnError::ProtocolLaunchFailed(failure)
    }
}

impl From<ExchangeFailure> for ConnectedTurnError {
    fn from(failure: ExchangeFailure) -> Self {
        ConnectedTurnError::ExchangeFailed(failure)
    }
}

impl From<ProtocolLaunchFailure> for TurnFailure {
    fn from(failure: ProtocolLaunchFailure) -> Self {
        TurnFailure::not_started(
            "protocol_launch_failed",
            failure_text::protocol_launch_detail(&failure),
            &failure,
        )
    }
}

impl From<ConnectedTurnError> for TurnFailure {
    fn from(error: ConnectedTurnError) -> Self {
        match error {
            ConnectedTurnError::TaskInvalid(problem) => TurnFailure::task_invalid(problem),
            ConnectedTurnError::RequestTooLarge(limit) => TurnFailure::too_large(limit),
            ConnectedTurnError::ExecutionDirectoryInvalid(problem) => {
                TurnFailure::directory(problem)
            }
            ConnectedTurnError::ProtocolLaunchFailed(failure) => failure.into(),
            ConnectedTurnError::ExchangeFailed(failure) => {
                TurnFailure::work_not_delivered(&failure)
            }
            ConnectedTurnError::DurableOutputFailed(failure) => {
                TurnFailure::record_not_kept(failure)
            }
            ConnectedTurnError::PlaceFailed(failure) => *failure,
        }
    }
}

/// The settings store and the guarded file access of the open project.
pub(super) fn stores<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<(tauri::State<'_, GlobalSettingsStore>, Arc<FsAccess>), TurnFailure> {
    let store = app
        .try_state::<GlobalSettingsStore>()
        .ok_or_else(|| super::resolver::unresolved("no_settings_store"))?;
    let fs = crate::fs::ide_instance(app)
        .ok_or_else(|| TurnFailure::directory(DirectoryProblem::Inaccessible))?;
    Ok((store, fs))
}

/// EAP-FR-ELSH: a pre-launch error with `code`.
pub(super) fn launch_failed(
    code: impl Into<String>,
    message: Option<String>,
) -> ConnectedTurnError {
    ConnectedTurnError::ProtocolLaunchFailed(ProtocolLaunchFailure { code: code.into(), message })
}

/// The task document of `turn`, checked against the limits (EAC-FR-07,
/// EAC-FR-08).
pub(super) fn checked_document(turn: &AgentTurn) -> Result<Vec<u8>, ConnectedTurnError> {
    turn.task.validate().map_err(ConnectedTurnError::TaskInvalid)?;
    turn.task.to_stdin_bytes().map_err(ConnectedTurnError::RequestTooLarge)
}

/// The session that `turn` continues, or its refusal where the session is of
/// another vendor (EAC-FR-WLOC).
pub(super) fn resume_of(turn: &AgentTurn, vendor: &str) -> Result<Option<SessionRef>, ()> {
    let Some(resume) = turn.task.resume.clone().filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    if resume.session_id.is_none() || resume.vendor.as_deref().is_some_and(|held| held != vendor) {
        return Err(());
    }
    Ok(Some(resume))
}

/// The report of a turn that stopped before the agent worked.
pub(super) fn stopped_early(stop: &Stop, started: Instant) -> TurnReport {
    let outcome = match stop.cause() {
        Some(StopCause::TimedOut) => ProcessOutcome::Timeout,
        _ => ProcessOutcome::Cancelled,
    };
    TurnReport::ended(outcome, started)
}

/// Run `step` unless the turn stops first.
pub(super) async fn unless_stopped<T>(
    stop: &Stop,
    step: impl std::future::Future<Output = T>,
) -> Option<T> {
    tokio::select! {
        biased;
        _ = stop.stopped() => None,
        value = step => Some(value),
    }
}

/// Ends when the wait ends; never where there is no wait.
pub(super) async fn interrupted(wait: &mut Option<SteeringWait>) {
    match wait {
        Some(wait) => wait.await,
        None => std::future::pending().await,
    }
}

/// One record for a turn that gave no report. Every error path is logged, the
/// ones a caller handles too.
pub(super) fn log_refusal<S>(sink: &S, error: &TurnFailure, started: Instant)
where
    S: LogSink + Clone + Send + 'static,
{
    logging::log_error(
        sink,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "agent execution refused before launch",
        log_fields! {
            "reason" => error.code.as_str(),
            "duration_ms" => started.elapsed().as_millis() as u64,
        },
    );
}
