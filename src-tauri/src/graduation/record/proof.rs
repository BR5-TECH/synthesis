//! The proof of delivery a run records (`POD-proof-of-delivery.md`, contract
//! surface `ProofRecord`).

use super::*;

/// POD contract surface: the state of the proof step of a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofState {
    /// POD-FR-AUVH, POD-FR-LWJV: the step does not apply to the run, or the
    /// project turned it off.
    #[default]
    Off,
    /// POD-FR-JUWC: the work is committed, and the proof turn did not start.
    Pending,
    /// POD-FR-DZLU: the proof turn runs.
    Running,
    /// POD-FR-IRCO: the page is committed.
    Saved,
    /// POD-FR-VSOX: the step ended with no page.
    Missing,
}

impl ProofState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Saved => "saved",
            Self::Missing => "missing",
        }
    }
}

/// POD-FR-VSOX: the turn failed.
pub const PROOF_TURN_FAILED: &str = "turn_failed";
/// POD-FR-VSOX: the turn timed out.
pub const PROOF_TIMED_OUT: &str = "timed_out";
/// POD-FR-VSOX: the turn was refused at launch.
pub const PROOF_LAUNCH_FAILED: &str = "launch_failed";
/// POD-FR-PEOG: the turn asked the author a question.
pub const PROOF_ASKED_QUESTION: &str = "proof_asked_question";
/// POD-FR-VSOX: no file at the output path.
pub const PROOF_FILE_MISSING: &str = "file_missing";
/// POD-FR-IRCO: the file does not start as an HTML document.
pub const PROOF_NOT_HTML: &str = "not_html";

/// POD contract surface `ProofRecord`: `GraduationRun.proof`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofRecord {
    pub state: ProofState,
    /// `.synthesis/proofs/<run id>.html`; saved alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The commit that holds the page; saved alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Bytes; saved alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Missing alone: one of the `PROOF_*` codes of this module.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ProofRecord {
    /// A record in `state` with no other field.
    pub fn of_state(state: ProofState) -> Self {
        ProofRecord { state, ..ProofRecord::default() }
    }

    /// POD-FR-IRCO: a saved page.
    pub fn saved(path: &str, commit: &str, size: u64) -> Self {
        ProofRecord {
            state: ProofState::Saved,
            path: Some(path.to_string()),
            commit: Some(commit.to_string()),
            size: Some(size),
            error: None,
        }
    }

    /// POD-FR-VSOX: a missing page with its error code.
    pub fn missing(code: &str) -> Self {
        ProofRecord { state: ProofState::Missing, error: Some(code.to_string()), ..Self::default() }
    }
}

/// POD-FR-NJGC: the output path of the page of `run_id`, relative to the root
/// of the working copy.
pub fn proof_path(run_id: &str) -> String {
    format!(".synthesis/proofs/{run_id}.html")
}
