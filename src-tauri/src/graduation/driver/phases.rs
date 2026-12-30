//! The phases the loop holds, and the bounds it counts
//! (`../../../specifications/ai/GRL-graduation-loop.md`).

/// GRL-FR-VYNX: the two phases of a pass.
pub const PART_WORK: &str = "work";
pub const PART_REVIEW: &str = "review";
/// The turn that stands outside a pass, at a stream update alone.
pub const PART_SEMANTIC_MERGE: &str = "semantic_merge";
/// GRL-FR-MWPQ: the two phases of one pass of a merge run.
pub const PART_MERGE_WORK: &str = "merge_work";
pub const PART_MERGE_REVIEW: &str = "merge_review";
/// GXD-FR-GMDI: the phase a merge run resumes at when its apply was blocked.
/// OCR-FR-CXPK: it is not the phase `apply` of an OpenSpec change run, and
/// only a merge run reads it.
/// No turn is dispatched and no pass is spent at this phase.
pub const PART_APPLY: &str = "apply";
/// GXD-FR-GMDI / OCR-FR-PBKH: the phase a rework run resumes at when its
/// finish was blocked. No turn is dispatched and no pass is spent at it.
pub const PART_RECORD: &str = "record";
/// GRL-FR-UNKD: the one turn of a PR summary run.
pub const PART_PR_SUMMARY: &str = "pr_summary";
/// GRL-FR-VCTL: the three parts of a drift run.
pub const PART_DRIFT_SCOPE: &str = "drift_scope";
pub const PART_DRIFT_COMPARE: &str = "drift_compare";
pub const PART_DRIFT_CONFIRM: &str = "drift_confirm";

/// GRL-FR-VCTL: whether `part` is a part of a drift run.
pub fn is_drift_part(part: &str) -> bool {
    matches!(part, PART_DRIFT_SCOPE | PART_DRIFT_COMPARE | PART_DRIFT_CONFIRM)
}
/// GXD-FR-KOEX / POD-FR-KCGG: the proof turn after the commit of a `ready`
/// review. GXD-FR-GMDI: also the phase a run resumes at when it stopped in
/// `proving` (POD-FR-HERX).
pub const PART_PROOF: &str = "proof";

/// GXD-FR-TJRV, GRD-FR-XVUD, POD-FR-HERX: the phase a run that stopped in
/// `state` resumes at, where it is not the work turn.
pub fn resume_part_of(state: crate::graduation::GraduationRunState) -> Option<&'static str> {
    match state {
        crate::graduation::GraduationRunState::Reviewing => Some(PART_REVIEW),
        crate::graduation::GraduationRunState::Proving => Some(PART_PROOF),
        _ => None,
    }
}

/// GRL-FR-ARPX: how many passes a run takes where the project configures no
/// budget of its own (`PSS-project-settings-storage.md` PSS-FR-QBNE).
///
/// A review that answers `revise` when the budget is spent rests the run for
/// the author rather than starting another pass: a loop that revises without a
/// bound spends the author's time and tokens re-deciding work it has already
/// been told about.
pub const DEFAULT_PASS_BUDGET: u32 = 2;

/// GRL-FR-ARPX: one review turn per pass.
pub const REVIEW_TURNS_PER_PASS: u32 = 1;

/// GRL-FR-TVXI: a verdict the application cannot read is asked again once. A
/// second consecutive unreadable verdict blocks the run.
pub const VERDICT_REFUSAL_BOUND: u32 = 2;

/// GRL-FR-QZFB: a blocker on the same condition rests the run for the author on
/// the second one.
///
/// Not configurable, on the terms GRL-FR-REPL sets for every other bound here.
pub const BLOCK_ATTEMPT_BOUND: u32 = 2;

/// GRL-FR-REPL: how long one agent turn may run where the project configures
/// no stage time limit of its own (`PSS-project-settings-storage.md`
/// PSS-FR-HVSM).
pub const DEFAULT_STAGE_TIME_LIMIT_MS: u64 = 3 * 60 * 60 * 1000;

/// GRL-FR-REPL: how much working and reviewing time one run may use where the
/// project configures no total time limit of its own
/// (`PSS-project-settings-storage.md` PSS-FR-RKTW).
pub const DEFAULT_TOTAL_TIME_LIMIT_MS: u64 = 5 * 60 * 60 * 1000;
