//! The git branch exchange of a protocol turn (`../core/GBX-git-branch-exchange.md`,
//! EAA-FR-OCTN, EAP-FR-SKNF).
//!
//! Both protocol executors use it: the snapshot before the first call, the
//! `exchange` object and the contract of the task document, and the apply
//! after a completed work turn. The git work of `crate::git_exchange` blocks,
//! so it runs on the blocking pool.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::protocol::{self, AgentTaskRequest, LimitName};
use super::{
    AgentExecution, AgentExecutionError, ExchangeFailure, ProcessOutcome, ProtocolLaunchFailure,
    TurnKind,
};
use crate::git_exchange::{
    self, short_id, ExchangeApplied, ExchangeError, ExchangeRemote, ExchangeTicket, ExchangeTurn,
};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

/// GBX-FR-MRUE: the run whose exchange branch a turn uses, and the remote
/// the branch lives on. The graduation loop supplies it with each turn.
#[derive(Clone)]
pub struct ExchangeScope {
    pub run_id: String,
    pub remote: Arc<dyn ExchangeRemote>,
    /// GBX-FR-MRUE: the paths that the run's ignore rules keep out of its
    /// change set besides the repository's own ignore rules.
    pub ignored: Arc<dyn Fn(&str) -> bool + Send + Sync>,
}

/// The code of a protocol turn in the git branch exchange that is not part
/// of a run. It has no branch to use.
pub const ERR_EXCHANGE_UNAVAILABLE: &str = "exchange_unavailable";

/// GBX-FR-BFVX: a refusal before the turn is a pre-launch error.
pub(super) fn launch_error(error: ExchangeError) -> AgentExecutionError {
    AgentExecutionError::ProtocolLaunchFailed(ProtocolLaunchFailure {
        code: error.code.to_string(),
        message: error.message,
    })
}

/// GBX-FR-BFVX: a failure after the turn.
pub(super) fn failed_after(error: ExchangeError) -> AgentExecutionError {
    AgentExecutionError::ExchangeFailed(ExchangeFailure {
        code: error.code.to_string(),
        message: error.message,
    })
}

/// GBX-FR-MRUE: make and push the snapshot of `directory`.
pub(super) async fn prepare<S: LogSink + Clone + Send + Sync + 'static>(
    sink: &S,
    scope: Option<&ExchangeScope>,
    directory: &Path,
) -> Result<ExchangeTicket, AgentExecutionError> {
    let Some(scope) = scope.cloned() else {
        // GBX-FR-VKRT: no turn starts.
        logging::log_warn(
            sink,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "git branch exchange step",
            log_fields! { "step" => "push_snapshot", "outcome" => ERR_EXCHANGE_UNAVAILABLE },
        );
        return Err(launch_error(ExchangeError { code: ERR_EXCHANGE_UNAVAILABLE, message: None }));
    };
    let log_sink = sink;
    let sink = sink.clone();
    let directory: PathBuf = directory.to_path_buf();
    let outcome = tokio::task::spawn_blocking(move || {
        git_exchange::prepare_exchange(
            &sink,
            &BUFFER,
            scope.remote.as_ref(),
            &scope.run_id,
            &directory,
            &*scope.ignored,
        )
    })
    .await;
    match outcome {
        Ok(result) => result.map_err(launch_error),
        Err(joined) => Err(launch_error(blocking_failed(log_sink, "push_snapshot", &joined))),
    }
}

/// GBX-FR-YTPA, GBX-FR-EVMK: after a completed result of a work kind, fetch
/// and apply the branch. Any other result applies nothing.
pub(super) async fn apply<S: LogSink + Clone + Send + Sync + 'static>(
    sink: &S,
    scope: Option<&ExchangeScope>,
    ticket: &ExchangeTicket,
    directory: &Path,
    turn_kind: TurnKind,
    execution: &AgentExecution,
) -> Result<Option<ExchangeApplied>, AgentExecutionError> {
    // GBX-FR-YTPA: only a completed turn applies. A turn that was
    // cancelled, timed out, or ended with a failed answer (or none) writes
    // nothing, whatever the agent pushed.
    let answered = execution
        .response
        .as_ref()
        .is_some_and(|response| response.outcome != protocol::AgentOutcome::Failure);
    if execution.process_outcome != ProcessOutcome::Completed || !answered {
        return Ok(None);
    }
    apply_change_set(sink, scope, ticket, directory, turn_kind).await
}

/// Fetch and apply the branch, whatever the turn ended with. A remote CLI turn
/// brings back the edits of a turn that did not complete (REX-FR-UHPR).
pub(super) async fn apply_change_set<S: LogSink + Clone + Send + Sync + 'static>(
    sink: &S,
    scope: Option<&ExchangeScope>,
    ticket: &ExchangeTicket,
    directory: &Path,
    turn_kind: TurnKind,
) -> Result<Option<ExchangeApplied>, AgentExecutionError> {
    let Some(scope) = scope.cloned() else { return Ok(None) };
    let turn = exchange_turn(turn_kind);
    let log_sink = sink;
    let sink = sink.clone();
    let directory: PathBuf = directory.to_path_buf();
    let ticket = ticket.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        git_exchange::apply_exchange(
            &sink,
            &BUFFER,
            scope.remote.as_ref(),
            &ticket,
            &directory,
            &*scope.ignored,
            turn,
        )
    })
    .await;
    match outcome {
        Ok(result) => result.map_err(failed_after),
        Err(joined) => Err(failed_after(blocking_failed(log_sink, "apply_tip", &joined))),
    }
}

/// GBX-FR-VKRT: the blocking task of a step ended without a result (it
/// panicked or was cancelled). The cause goes on one line into the error and
/// one log record.
fn blocking_failed<S: LogSink + Clone + Send + Sync + 'static>(
    sink: &S,
    step: &str,
    joined: &tokio::task::JoinError,
) -> ExchangeError {
    let cause =
        if joined.is_panic() { "the git task panicked" } else { "the git task was cancelled" };
    logging::log_warn(
        sink,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "git branch exchange step",
        log_fields! { "step" => step, "outcome" => git_exchange::ERR_LOCAL_FAILED, "cause" => cause },
    );
    ExchangeError { code: git_exchange::ERR_LOCAL_FAILED, message: Some(cause.to_string()) }
}

/// GBX-FR-YTPA, GBX-FR-EVMK: `work` and `merge_work` apply their tip. Every
/// other kind reads the branch and changes nothing.
pub fn exchange_turn(turn_kind: TurnKind) -> ExchangeTurn {
    match turn_kind {
        // GXD-FR-KOEX: the proof turn writes a file, as a work turn does.
        TurnKind::Work | TurnKind::MergeWork | TurnKind::Proof => ExchangeTurn::Work,
        _ => ExchangeTurn::Review,
    }
}

/// GBX-FR-WDNS, GBX-FR-UHQS, EAA-FR-LJAW: the task document of an exchange
/// turn: the task with `input.exchange`, and the contract that tells the
/// agent to push to the branch.
pub(super) fn exchange_document(
    task: &AgentTaskRequest,
    ticket: &ExchangeTicket,
) -> Result<Vec<u8>, LimitName> {
    let mut task = task.clone();
    task.input.get_or_insert_with(Default::default).insert("exchange".into(), ticket.input_value());
    task.to_document_bytes(&protocol::EXCHANGE_RESPONSE_CONTRACT)
}

/// GBX-FR-AKRE: the summary of the pushed snapshot.
pub(super) fn pushed_summary(ticket: &ExchangeTicket) -> String {
    format!("Pushed snapshot {} to {}", short_id(&ticket.base_commit), ticket.branch)
}

/// GBX-FR-AKRE: the summary of the fetched branch.
pub(super) fn fetched_summary(ticket: &ExchangeTicket, applied: &ExchangeApplied) -> String {
    match applied.commits {
        0 => format!("The agent pushed no commits to {}", ticket.branch),
        1 => format!("The agent pushed 1 commit to {} ({})", ticket.branch, short_id(&applied.tip)),
        n => format!(
            "The agent pushed {n} commits to {} ({}..{})",
            ticket.branch,
            short_id(&ticket.base_commit),
            short_id(&applied.tip)
        ),
    }
}

/// GBX-FR-AKRE: the summary of the applied difference.
pub(super) fn applied_summary(ticket: &ExchangeTicket, applied: &ExchangeApplied) -> String {
    match applied.files {
        1 => format!("Applied 1 file from {}", ticket.branch),
        n => format!("Applied {n} files from {}", ticket.branch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket() -> ExchangeTicket {
        ExchangeTicket {
            run_id: "r1".into(),
            repository_url: "https://github.com/acme/w.git".into(),
            branch: "synthesis-work/exchange/r1".into(),
            base_commit: "0123456789abcdef0123456789abcdef01234567".into(),
        }
    }

    // GBX-FR-AKRE: each step names the branch and the short commit ids, and
    // no file content.
    #[test]
    fn each_step_summary_names_the_branch_and_short_ids() {
        let t = ticket();
        assert_eq!(pushed_summary(&t), "Pushed snapshot 0123456 to synthesis-work/exchange/r1");
        let applied = ExchangeApplied {
            commits: 3,
            files: 5,
            tip: "fedcba9876543210fedcba9876543210fedcba98".into(),
        };
        assert_eq!(
            fetched_summary(&t, &applied),
            "The agent pushed 3 commits to synthesis-work/exchange/r1 (0123456..fedcba9)"
        );
        assert_eq!(
            applied_summary(&t, &applied),
            "Applied 5 files from synthesis-work/exchange/r1"
        );
        let none = ExchangeApplied { commits: 0, files: 0, tip: t.base_commit.clone() };
        assert_eq!(
            fetched_summary(&t, &none),
            "The agent pushed no commits to synthesis-work/exchange/r1"
        );
    }

    // GBX-FR-WDNS, GBX-FR-UHQS, EAA-FR-LJAW: the document holds the task,
    // `input.exchange`, and the contract that names the branch rules.
    #[test]
    fn the_exchange_document_holds_the_branch_and_its_contract() {
        let task: AgentTaskRequest = serde_json::from_value(serde_json::json!({
            "protocol_version": 1,
            "instruction": "Do it.",
            "input": { "run_id": "r1" },
            "execution": { "timeout_ms": 60000, "cancellation": "caller_controlled" },
        }))
        .unwrap();
        let bytes = exchange_document(&task, &ticket()).unwrap();
        let document: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(document["input"]["run_id"], "r1");
        assert_eq!(document["input"]["exchange"]["branch"], "synthesis-work/exchange/r1");
        assert_eq!(document["input"]["exchange"]["base_commit"], ticket().base_commit);
        assert_eq!(
            document["input"]["exchange"]["repository_url"],
            "https://github.com/acme/w.git"
        );
        let contract = document["response_contract"].as_str().unwrap();
        assert!(contract.starts_with(protocol::RESPONSE_CONTRACT.trim_end()));
        assert!(contract.contains("rewrite the history"));
        assert!(contract.contains("base_commit"));
        assert_eq!(document["execution"]["timeout_ms"], 60000);
    }

    // GBX-FR-YTPA, GBX-FR-EVMK: only the work kinds apply a tip.
    #[test]
    fn only_work_kinds_apply() {
        assert_eq!(exchange_turn(TurnKind::Work), ExchangeTurn::Work);
        assert_eq!(exchange_turn(TurnKind::MergeWork), ExchangeTurn::Work);
        assert_eq!(exchange_turn(TurnKind::Review), ExchangeTurn::Review);
        assert_eq!(exchange_turn(TurnKind::MergeReview), ExchangeTurn::Review);
    }
}
