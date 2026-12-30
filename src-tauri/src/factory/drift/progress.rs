//! The rules of a check over its parts (DRF-FR-QDRM to DRF-FR-SNGH,
//! DRF-FR-QBZE). Pure: they read and change one [`StoredCheck`].

use std::collections::BTreeSet;

use super::model::{
    Difference, DifferenceState, EndReason, NotChecked, Part, PartState, StoredCheck,
    FAILED_IN_A_ROW, MAX_DIFFERENCES, MAX_SIDES,
};
use super::text::same_text;

/// What the run of a check does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// DRF-FR-XQZZ: the parts are not known yet.
    Scope,
    /// The first part that is not finished, by its position.
    Part(usize),
    /// DRF-FR-NYEK: the run completes.
    End(EndReason),
    /// DRF-FR-SNGH, DRF-FR-NYEK: the run fails, with the cause of its last part.
    Fail,
}

/// What one part gave after its compare step and its confirm step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartOutcome {
    pub differences: Vec<Difference>,
    /// DRF-FR-QDRM: the agent said that the part has more.
    pub more: bool,
    pub dropped: usize,
    pub not_checked: Vec<NotChecked>,
    /// DRF-FR-VTMV.
    pub planned: usize,
    /// DRF-FR-BVEA.
    pub known: BTreeSet<String>,
}

/// What became of a difference that a check gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Added {
    New,
    /// DRF-FR-QBZE.
    Joined,
    /// DRF-FR-QDRM: the check has 100 differences.
    Full,
}

impl StoredCheck {
    /// DRF-FR-QDRM: how many differences the check can still take.
    pub fn room(&self) -> usize {
        MAX_DIFFERENCES.saturating_sub(self.differences.len())
    }

    /// DRF-FR-SNGH: how many parts failed one after the other, up to `at`.
    fn failed_before(&self, at: usize) -> usize {
        self.parts[..at].iter().rev().take_while(|p| p.state == PartState::NotChecked).count()
    }

    fn any_checked(&self) -> bool {
        self.parts.iter().any(|p| p.state.was_checked())
    }

    /// The next step of the run.
    pub fn next(&self) -> Next {
        if !self.scoped {
            return Next::Scope;
        }
        let waiting = self.parts.iter().position(|p| p.state == PartState::Waiting);
        let at = waiting.unwrap_or(self.parts.len());
        if self.failed_before(at) >= FAILED_IN_A_ROW {
            return Next::Fail;
        }
        // DRF-FR-NYEK: a part that is checked in part has more, so a full check
        // whose last part has more did not check all of it.
        let more = self.parts.iter().any(|p| p.state == PartState::PartlyChecked);
        match waiting {
            _ if self.room() == 0 && (waiting.is_some() || more) => Next::End(EndReason::PageFull),
            Some(at) => Next::Part(at),
            None if self.any_checked() => Next::End(EndReason::AllChecked),
            None => Next::Fail,
        }
    }

    /// DRF-FR-NYEK: what the end of the total time means: the end of the check
    /// where a part was checked, and nothing otherwise.
    pub fn time_is_up(&self) -> Option<EndReason> {
        self.any_checked().then_some(EndReason::TimeLimit)
    }

    /// DRF-FR-XQZZ: the parts of the scope step.
    pub fn take_parts(&mut self, parts: Vec<Part>) {
        self.parts = parts;
        self.scoped = true;
    }

    /// DRF-FR-SNGH: a part whose turn failed.
    pub fn fail_part(&mut self, at: usize, cause: &str) {
        if let Some(part) = self.parts.get_mut(at) {
            part.state = PartState::NotChecked;
            part.cause = Some(cause.to_string());
        }
    }

    /// DRF-FR-CDVO, DRF-FR-QDRM, DRF-FR-QBZE: keep what a part gave. Answers how
    /// many differences are new.
    pub fn finish_part(&mut self, at: usize, outcome: PartOutcome) -> usize {
        let mut cut = false;
        let mut added = 0;
        for found in outcome.differences {
            match self.add(found) {
                Added::New => added += 1,
                Added::Joined => {}
                Added::Full => {
                    cut = true;
                    break;
                }
            }
        }
        self.planned = self.planned.saturating_add(outcome.planned);
        self.found_again(outcome.known);
        if let Some(part) = self.parts.get_mut(at) {
            let whole = !(outcome.more || cut);
            part.state = if whole { PartState::Checked } else { PartState::PartlyChecked };
            part.cause = None;
            part.dropped = outcome.dropped;
            part.not_checked = outcome.not_checked;
        }
        added
    }

    /// DRF-FR-BVEA: the agent found these again. One of this check is no earlier one.
    pub fn found_again(&mut self, known: BTreeSet<String>) {
        let mine = |id: &String| self.difference(id).is_some();
        let earlier: Vec<String> = known.into_iter().filter(|id| !mine(id)).collect();
        self.known.extend(earlier);
    }

    /// Keep one difference, with an id and a basis.
    pub fn add(&mut self, mut found: Difference) -> Added {
        if self.join(&found) {
            return Added::Joined;
        }
        if self.room() == 0 {
            return Added::Full;
        }
        found.id = format!("{}-{}", self.id, self.differences.len() + 1);
        found.refresh_basis();
        self.differences.push(found);
        self.found_at = Some(crate::notes::now_rfc3339());
        Added::New
    }

    /// DRF-FR-QBZE: put a difference into an open one with the same decision and
    /// the same statement. Answers whether there was one.
    fn join(&mut self, found: &Difference) -> bool {
        let Some(decision) = &found.decision else { return false };
        let same = self.differences.iter_mut().find(|held| {
            held.state == DifferenceState::Open
                && held.decision.as_ref().is_some_and(|d| d.commit == decision.commit)
                && same_text(&held.statement, &found.statement)
        });
        let Some(held) = same else { return false };
        for id in &found.feature_ids {
            if !held.feature_ids.contains(id) {
                held.feature_ids.push(id.clone());
            }
        }
        for side in &found.sides {
            if !held.sides.contains(side) && held.sides.len() < MAX_SIDES {
                held.sides.push(side.clone());
            }
        }
        for (into, from) in [
            (&mut held.answers.design, &found.answers.design),
            (&mut held.answers.built, &found.answers.built),
        ] {
            for edit in &from.edits {
                if !into.edits.contains(edit) {
                    into.edits.push(edit.clone());
                }
            }
        }
        held.refresh_basis();
        true
    }
}

/// DRF-FR-IPTN, DRF-FR-LMSC: the parts that a follow-up check takes from an
/// earlier one, in their order. A part whose files all are gone is left out.
pub fn parts_left(earlier: &StoredCheck, exists: impl Fn(&str) -> bool) -> Vec<Part> {
    earlier
        .parts
        .iter()
        .filter(|part| part.state != PartState::Checked)
        .filter(|part| {
            let files = || part.specifications.iter().chain(&part.code_paths);
            files().next().is_none() || files().any(|path| exists(path))
        })
        .map(|part| Part {
            title: part.title.clone(),
            feature_ids: part.feature_ids.clone(),
            specifications: part
                .specifications
                .iter()
                .filter(|path| exists(path))
                .cloned()
                .collect(),
            code_paths: part.code_paths.iter().filter(|path| exists(path)).cloned().collect(),
            ..Part::default()
        })
        .collect()
}
