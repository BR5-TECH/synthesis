//! DIB-FR-PGHP, DIB-FR-OTGI: the adapters `follow_ups` and `agent_notes`.
//! Their source is the run record of each run of each Factory item (per
//! `RNF-run-notes-and-follow-ups.md`). A note and a follow-up outlive the run
//! that made them (RNF-FR-BTXR), so every run of the item counts, and not
//! only its latest run: each run in start order, a discarded run included.

use crate::factory::inbox::model::{InboxKind, ProposalRef};
use crate::factory::orchestrator::model::FactoryItem;
use crate::graduation::{
    AgentNote, AgentNoteLevel, AgentNoteState, FollowUp, FollowUpState, GraduationRun,
};

use super::runs::run_item;
use super::{AdapterInputs, InboundItem};

/// DIB-FR-OTGI: the count of characters of the note text in the title.
pub const NOTE_TITLE_CHARS: usize = 120;

/// The notes and the follow-ups of one run record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunEntries {
    pub notes: Vec<AgentNote>,
    pub follow_ups: Vec<FollowUp>,
}

impl RunEntries {
    pub fn of(run: &GraduationRun) -> Self {
        RunEntries { notes: run.agent_notes.clone(), follow_ups: run.follow_ups.clone() }
    }

    /// A record that holds no note and no follow-up gives nothing to keep.
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty() && self.follow_ups.is_empty()
    }
}

/// The run ids of the item `item_id`: each run in start order. A run id comes
/// one time only.
pub fn run_ids_of(
    store: &crate::factory::orchestrator::store::StateFile,
    item_id: &str,
) -> Vec<String> {
    let Some(record) = store.task(item_id) else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    for id in &record.runs {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

/// Each run of each Factory item that has a run record with entries.
fn runs_with_entries<'a>(
    inputs: &'a AdapterInputs<'_>,
) -> impl Iterator<Item = (&'a FactoryItem, String, &'a RunEntries)> + 'a {
    let base = inputs.base;
    base.items.iter().flat_map(move |item| {
        run_ids_of(base.store, &item.item_id).into_iter().filter_map(move |run_id| {
            inputs.run_entries.get(&run_id).map(|entries| (item, run_id, entries))
        })
    })
}

/// The item of one entry of a run. DIB-FR-SHUT: its source joins the run id
/// and the entry id, so the id stays the same from one call to the next.
fn entry_item(
    inputs: &AdapterInputs<'_>,
    kind: InboxKind,
    item: &FactoryItem,
    run_id: &str,
    entry: (&str, &'static str, String, &str),
) -> InboundItem {
    let (entry_id, ref_kind, title, at) = entry;
    let mut out = run_item(inputs, kind, item, run_id.to_string(), at.to_string());
    out.source = Some(format!("{run_id}:{entry_id}"));
    out.title = title;
    out.proposal_ref = Some(ProposalRef { kind: ref_kind, id: entry_id.to_string() });
    out
}

/// FBR-FR-HWAJ: each note of the level `warning` that the author has not read,
/// as the item id, the run id, and the note id.
pub fn unread_warnings(
    snapshot: &crate::factory::orchestrator::snapshot::Snapshot,
    entries: &std::collections::HashMap<String, RunEntries>,
) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for item in &snapshot.view.items {
        for run_id in run_ids_of(&snapshot.store, &item.item_id) {
            let notes = entries.get(&run_id).map(|e| e.notes.as_slice()).unwrap_or_default();
            let unread = notes
                .iter()
                .filter(|n| n.level == AgentNoteLevel::Warning && n.state == AgentNoteState::New);
            out.extend(unread.map(|n| (item.item_id.clone(), run_id.clone(), n.id.clone())));
        }
    }
    out
}

/// DIB-FR-PGHP: a follow-up item for each follow-up in `proposed`.
pub fn follow_ups(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let mut out = Vec::new();
    for (item, run_id, entries) in runs_with_entries(inputs) {
        for f in entries.follow_ups.iter().filter(|f| f.state == FollowUpState::Proposed) {
            let entry = (f.id.as_str(), "follow_up", f.title.clone(), f.at.as_str());
            out.push(entry_item(inputs, InboxKind::FollowUp, item, &run_id, entry));
        }
    }
    out
}

/// DIB-FR-OTGI: the title of a note, the first characters of its text.
pub fn note_title(text: &str) -> String {
    text.chars().take(NOTE_TITLE_CHARS).collect()
}

/// DIB-FR-OTGI: an agent note item for each note of the level `warning` in
/// the state `new`. A note of the level `info` makes no item.
pub fn agent_notes(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let mut out = Vec::new();
    for (item, run_id, entries) in runs_with_entries(inputs) {
        let waiting = entries
            .notes
            .iter()
            .filter(|n| n.level == AgentNoteLevel::Warning && n.state == AgentNoteState::New);
        for n in waiting {
            let entry = (n.id.as_str(), "note", note_title(&n.text), n.at.as_str());
            out.push(entry_item(inputs, InboxKind::AgentNote, item, &run_id, entry));
        }
    }
    out
}
