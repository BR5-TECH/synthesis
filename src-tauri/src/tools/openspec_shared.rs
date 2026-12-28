//! What the three OpenSpec read tools share (`LOS-list-openspec-specs-tool.md`,
//! `ROS-read-openspec-spec-tool.md`, `LOC-list-openspec-changes-tool.md`).
//!
//! The project resolution, the refusals that read the same in the three, and
//! the move of a read onto a blocking thread. Each tool keeps its own name,
//! description, schema, output, and log record.

use crate::project_scope::context::JoinLogged as _;
use tauri::Manager;

use super::refusals::FixedKind;
use super::{require_stored_root, ToolRefusal};
use crate::openspec::{OpenSpec, OpenSpecReadError};

#[cfg(test)]
mod tests;

/// LOS, ROS, LOC: the **OpenSpec unavailable** refusal.
pub const UNAVAILABLE: &str = "OpenSpec cannot be read in this project now. The OpenSpec mode is off, or the OpenSpec CLI on this machine is missing, too old, or does not work.";

/// LOS-FR-IEDQ, ROS-FR-MOFU, LOC-FR-YEQH: the **OpenSpec did not answer**
/// refusal.
pub const NO_ANSWER: &str = "The OpenSpec CLI did not finish, also after one more try. Do not call this tool again in this turn.";

/// LOS, ROS, LOC: the **OpenSpec unavailable** refusal, kind `Other`, not
/// retryable.
pub fn unavailable() -> ToolRefusal {
    ToolRefusal::Fixed {
        kind: FixedKind::Other,
        message: UNAVAILABLE,
        code: "openspec_unavailable",
        retryable: false,
    }
}

/// LOS-FR-IEDQ, ROS-FR-MOFU, LOC-FR-YEQH: the **OpenSpec did not answer**
/// refusal, kind `Other`, not retryable: the seam already ran the read twice
/// (LOS-FR-GPCY, LOC-FR-UBZT).
pub fn no_answer() -> ToolRefusal {
    ToolRefusal::Fixed {
        kind: FixedKind::Other,
        message: NO_ANSWER,
        code: "openspec_no_answer",
        retryable: false,
    }
}

/// LOS, ROS, LOC: the **OpenSpec read failed** refusal, with the tool's own
/// sentence. Kind `Other`, not retryable.
pub fn read_failed(message: &'static str) -> ToolRefusal {
    ToolRefusal::Fixed {
        kind: FixedKind::Other,
        message,
        code: "openspec_read_failed",
        retryable: false,
    }
}

/// LOS-FR-SBNB, LOS-FR-IEDQ, ROS-FR-MOFU, LOC-FR-YEQH: the refusal of a seam
/// error that reads the same in the three tools, or `None` for an error that
/// only `read_openspec_spec` can meet. No CLI output and no diagnostic reaches
/// a message (OFP-FR-WRDX): every message is fixed text.
pub fn common_refusal(
    error: &OpenSpecReadError,
    read_failed_message: &'static str,
) -> Option<ToolRefusal> {
    match error {
        OpenSpecReadError::NoOpenProject => Some(ToolRefusal::NoProjectOpen),
        OpenSpecReadError::OpenSpecModeInactive
        | OpenSpecReadError::CliUnavailable(_)
        | OpenSpecReadError::CliOutputUnreadable => Some(unavailable()),
        OpenSpecReadError::CliTimedOut { .. } | OpenSpecReadError::CliFailed { .. } => {
            Some(no_answer())
        }
        OpenSpecReadError::CliRejected { .. } => Some(read_failed(read_failed_message)),
        OpenSpecReadError::InvalidCapabilityId | OpenSpecReadError::CapabilityNotFound => None,
        // No read tool names a change or a stream, so none of these reach a tool.
        OpenSpecReadError::UnknownStream
        | OpenSpecReadError::InvalidChangeName
        | OpenSpecReadError::ChangeNotFound
        | OpenSpecReadError::ChangeArchived { .. } => Some(read_failed(read_failed_message)),
    }
}

/// TLC-FR-13: the project root, or the shared refusal. It is the root that knows
/// the settings, because the seam reads the OpenSpec mode (PSS-FR-IMDN) before it
/// reads the `openspec/` folder. No tool here takes a path. The seam is
/// the application's one instance; a missing one reads as unavailable.
pub fn resolve<'a, R: tauri::Runtime>(
    app: &'a tauri::AppHandle<R>,
    session: &str,
) -> Result<(crate::fs::RootFs, tauri::State<'a, OpenSpec>), ToolRefusal> {
    let root = require_stored_root(app, session)?;
    let seam = app.try_state::<OpenSpec>().ok_or_else(unavailable)?;
    Ok((root, seam))
}

/// A read of the seam runs CLI processes, so it runs on a blocking thread and
/// never on the thread that drives the turn (TLC-FR-16).
pub async fn on_blocking_thread<T, F>(work: F, lost: T) -> T
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    crate::project_scope::context::spawn_blocking(work)
        .await
        .join_logged(&crate::logging::Unpublished, "tools::openspec_shared::on_blocking_thread")
        .unwrap_or(lost)
}
