//! The git branch exchange as the activity of a connected turn (GBX-FR-AKRE).

use std::path::Path;

use super::emit::{TurnEmitter, CHANNEL_EXECUTOR};
use super::ConnectedTurnError;
use crate::git_exchange::ExchangeTicket;
use crate::implementation_agents::{exchange_turn, ActivityKind, AgentTurn, TurnReport};
use crate::logging::LogSink;

/// GBX-FR-MRUE: push the snapshot before the first call, and give the ticket
/// with the task document that names the branch.
pub(in crate::implementation_agents) async fn push<S: LogSink + Clone + Send + Sync + 'static>(
    emitter: &TurnEmitter<S>,
    turn: &AgentTurn,
    directory: &Path,
) -> Result<(ExchangeTicket, Vec<u8>), ConnectedTurnError> {
    let ticket =
        exchange_turn::prepare(&emitter.log, turn.workspace.exchange.as_ref(), directory).await?;
    let pushed = exchange_turn::pushed_summary(&ticket);
    emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Exchange, &pushed, &pushed);
    let document = exchange_turn::exchange_document(&turn.task, &ticket)
        .map_err(ConnectedTurnError::RequestTooLarge)?;
    Ok((ticket, document))
}

/// GBX-FR-YTPA: a completed work-kind turn applies the branch.
pub(in crate::implementation_agents) async fn apply<S: LogSink + Clone + Send + Sync + 'static>(
    emitter: &TurnEmitter<S>,
    turn: &AgentTurn,
    ticket: &ExchangeTicket,
    directory: &Path,
    report: &TurnReport,
) -> Result<(), ConnectedTurnError> {
    let applied = exchange_turn::apply(
        &emitter.log,
        turn.workspace.exchange.as_ref(),
        ticket,
        directory,
        turn.kind,
        report,
    )
    .await?;
    if let Some(applied) = applied {
        let fetched = exchange_turn::fetched_summary(ticket, &applied);
        emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Exchange, &fetched, &fetched);
        let written = exchange_turn::applied_summary(ticket, &applied);
        emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Exchange, &written, &written);
    }
    Ok(())
}
