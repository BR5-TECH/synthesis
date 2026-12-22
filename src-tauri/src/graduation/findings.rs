//! The findings ledger of a run: the IDs and the statuses of its review
//! findings, and the re-check a review gives of the open ones
//! (`GRL-graduation-loop.md` GRL-FR-FZAB, GRL-FR-ADGD, GRL-FR-AXSN,
//! GRL-FR-AKGT, GRL-FR-VLZG; `GXD-graduation-execution.md` GXD-FR-MCKO).
//!
//! Pure functions of a checkpoint and a verdict. The loop decides when a
//! verdict is accepted and writes the run.

use super::*;

/// GRL-FR-AKGT: the longest note of an unresolved finding, in characters.
pub const MAX_NOTE_CHARS: usize = 1000;

/// GRL-FR-ADGD: where one finding of a run stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingStatus {
    Open,
    Resolved,
    Advisory,
}

/// GXD-FR-MCKO: one entry of the findings ledger.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindingRecord {
    /// The pass of the review that found it.
    pub pass: u32,
    /// The finding, with its ID.
    pub finding: ReviewFinding,
    pub status: FindingStatus,
    /// How many later reviews answered `unresolved`.
    #[serde(default)]
    pub unresolved_count: u32,
    /// The note of the latest `unresolved` answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl FindingRecord {
    /// GRL-FR-FZAB: the ID of the finding. Each entry of the ledger has one.
    pub fn id(&self) -> &str {
        self.finding.id.as_deref().unwrap_or_default()
    }
}

/// GRL-FR-OFRC: what was wrong with the `prior_findings` of a refused verdict.
/// It names IDs of the application alone, so it holds no text of the agent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PriorFindingsRefusal {
    pub missing: Vec<String>,
    pub repeated: Vec<String>,
    pub without_note: Vec<String>,
    /// How many entries name no open finding.
    pub unknown_count: u32,
    pub out_of_order: bool,
}

/// GRL-FR-AKGT, GRL-FR-VLZG: why the re-check of a verdict is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PriorRefusal {
    Mismatch(PriorFindingsRefusal),
    UnresolvedReady,
}

impl PriorRefusal {
    /// GRL-FR-MZHT: the refusal names.
    pub const MISMATCH: &'static str = "prior_findings_mismatch";
    pub const UNRESOLVED_READY: &'static str = "prior_unresolved_ready";

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mismatch(_) => Self::MISMATCH,
            Self::UnresolvedReady => Self::UNRESOLVED_READY,
        }
    }
}

impl PriorCheck {
    fn has_valid_note(&self) -> bool {
        self.note
            .as_deref()
            .is_some_and(|n| !n.trim().is_empty() && n.chars().count() <= MAX_NOTE_CHARS)
    }

    pub fn is_unresolved(&self) -> bool {
        self.status == PriorStatus::Unresolved
    }
}

impl GraduationCheckpoint {
    /// GRL-FR-AXSN: the open finding set, by pass and then by number. The
    /// ledger is kept in that order.
    pub fn open_findings(&self) -> Vec<&FindingRecord> {
        self.findings.iter().filter(|r| r.status == FindingStatus::Open).collect()
    }

    /// GRL-FR-AKGT, GRL-FR-VLZG: whether a verdict answers every open finding
    /// once, in order, with a note where it is still wrong, and does not call
    /// work ready that it says is not.
    pub fn check_prior_findings(&self, verdict: &ReviewVerdict) -> Result<(), PriorRefusal> {
        let open: Vec<&str> = self.open_findings().iter().map(|r| r.id()).collect();
        let given: Vec<&str> = verdict.prior_findings.iter().map(|p| p.id.as_str()).collect();
        let count = |id: &str| given.iter().filter(|g| **g == id).count();
        let ids = |keep: &dyn Fn(&str) -> bool| -> Vec<String> {
            open.iter().filter(|id| keep(id)).map(|id| id.to_string()).collect()
        };
        let refusal = PriorFindingsRefusal {
            missing: ids(&|id| count(id) == 0),
            repeated: ids(&|id| count(id) > 1),
            without_note: ids(&|id| {
                verdict
                    .prior_findings
                    .iter()
                    .any(|p| p.id == id && p.is_unresolved() && !p.has_valid_note())
            }),
            unknown_count: given.iter().filter(|g| !open.contains(g)).count() as u32,
            out_of_order: {
                let places: Vec<usize> =
                    given.iter().filter_map(|g| open.iter().position(|o| o == g)).collect();
                places.windows(2).any(|pair| pair[0] > pair[1])
            },
        };
        if refusal != PriorFindingsRefusal::default() {
            return Err(PriorRefusal::Mismatch(refusal));
        }
        let unresolved = verdict.prior_findings.iter().any(PriorCheck::is_unresolved);
        if verdict.verdict == ReviewOutcome::Ready && unresolved {
            return Err(PriorRefusal::UnresolvedReady);
        }
        Ok(())
    }

    /// GRL-FR-UQNV: the severities of what stands after a verdict: its
    /// unresolved findings and its new ones.
    pub fn standing_severities(&self, verdict: &ReviewVerdict) -> Vec<ReviewSeverity> {
        let unresolved =
            |id: &str| verdict.prior_findings.iter().any(|p| p.id == id && p.is_unresolved());
        self.open_findings()
            .into_iter()
            .filter(|r| unresolved(r.id()))
            .map(|r| r.finding.severity)
            .chain(verdict.findings.iter().map(|f| f.severity))
            .collect()
    }

    /// GRL-FR-FZAB, GRL-FR-ADGD, GRL-FR-PUSL: record an accepted verdict of a
    /// review of `pass`. The new findings of `verdict` get their IDs, and an
    /// ID that the agent wrote is dropped. The caller saves the run.
    pub fn record_findings(&mut self, pass: u32, verdict: &mut ReviewVerdict, advisory: bool) {
        for check in &verdict.prior_findings {
            let Some(record) = self
                .findings
                .iter_mut()
                .find(|r| r.status == FindingStatus::Open && r.id() == check.id)
            else {
                continue;
            };
            match check.status {
                PriorStatus::Resolved => record.status = FindingStatus::Resolved,
                PriorStatus::Unresolved => {
                    record.unresolved_count += 1;
                    record.note.clone_from(&check.note);
                    if advisory {
                        record.status = FindingStatus::Advisory;
                    }
                }
            }
        }
        // The position in the verdict is not enough: a run that continues from
        // a plan rest is reviewed again in the same pass.
        let mut number = self.findings.iter().filter(|r| r.pass == pass).count();
        for finding in &mut verdict.findings {
            number += 1;
            finding.id = Some(format!("R{pass}.{number}"));
            self.findings.push(FindingRecord {
                pass,
                finding: finding.clone(),
                status: if advisory { FindingStatus::Advisory } else { FindingStatus::Open },
                unresolved_count: 0,
                note: None,
            });
        }
    }
}

#[cfg(test)]
mod tests;
