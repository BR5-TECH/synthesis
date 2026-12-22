//! DIB-FR-YAIQ, DIB-FR-BWMG, DIB-FR-VUWC, DIB-FR-JBAS, DIB-FR-WQQN,
//! DIB-FR-SHUT: the core of the decision inbox. It asks each inbound adapter
//! for its items, and gives each item its group, its id, and its place in the
//! order. An adapter whose source did not read contributes no item.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use super::adapters::{Adapter, AdapterInputs, InboundItem, ADAPTERS};
use super::model::InboxItem;

/// DIB-FR-VUWC, DIB-FR-IJHY: what the reads of the sources outside the
/// snapshot gave, by adapter name.
#[derive(Debug, Default)]
pub struct Reads {
    /// The error kind of each adapter whose source did not read.
    pub faults: BTreeMap<&'static str, &'static str>,
    /// The time each adapter spent to read its source.
    pub durations: BTreeMap<&'static str, Duration>,
}

impl Reads {
    /// Read the source of `adapter` with `read`, and keep its time and its
    /// error kind. Answers `None` where the read failed.
    pub fn timed<T>(
        &mut self,
        adapter: &'static str,
        read: impl FnOnce() -> Result<T, &'static str>,
    ) -> Option<T> {
        let started = Instant::now();
        let result = read();
        *self.durations.entry(adapter).or_default() += started.elapsed();
        match result {
            Ok(value) => Some(value),
            Err(kind) => {
                self.faults.insert(adapter, kind);
                None
            }
        }
    }

    /// Read one source that `adapters` share with `read`. Each adapter keeps
    /// the time of the read, and each keeps its error kind where it failed.
    pub fn timed_shared<T>(
        &mut self,
        adapters: &[&'static str],
        read: impl FnOnce() -> Result<T, &'static str>,
    ) -> Option<T> {
        let started = Instant::now();
        let result = read();
        let elapsed = started.elapsed();
        for adapter in adapters {
            *self.durations.entry(adapter).or_default() += elapsed;
        }
        match result {
            Ok(value) => Some(value),
            Err(kind) => {
                for adapter in adapters {
                    self.faults.insert(adapter, kind);
                }
                None
            }
        }
    }
}

/// DIB-FR-IJHY, DIB-FR-VUWC: the outcome of one adapter in one call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterReport {
    pub name: &'static str,
    /// The time to read its source and to make its items.
    pub duration: Duration,
    /// The error kind where its source did not read.
    pub fault: Option<&'static str>,
}

/// The inbox, and what each adapter did to make it.
#[derive(Clone, Debug)]
pub struct Assembled {
    pub items: Vec<InboxItem>,
    pub reports: Vec<AdapterReport>,
}

/// DIB-FR-SHUT, DIB-FR-JBAS: the item, with its id from its kind and its
/// source, and the group of its kind.
fn finish(item: InboundItem) -> InboxItem {
    let id = match &item.source {
        Some(source) => format!("{}:{source}", item.kind.as_str()),
        None => item.kind.as_str().to_string(),
    };
    InboxItem {
        id,
        kind: item.kind,
        group: item.kind.group(),
        title: item.title,
        item_id: item.item_id,
        item_ids: item.item_ids,
        feature_ids: item.feature_ids,
        run_id: item.run_id,
        proposal_ref: item.proposal_ref,
        asked_by: item.asked_by,
        waiting_count: item.waiting_count,
        live_until: item.live_until,
        since: item.since,
        review_verdict: item.review_verdict,
        review_count: item.review_count,
        proof_attached: item.proof_attached,
    }
}

/// DIB-FR-YAIQ: the union of the items of `adapters`, in list order.
pub fn assemble_with(adapters: &[Adapter], inputs: &AdapterInputs<'_>, reads: &Reads) -> Assembled {
    let mut items: Vec<InboxItem> = Vec::new();
    let mut reports: Vec<AdapterReport> = Vec::new();
    for adapter in adapters {
        let read = reads.durations.get(adapter.name).copied().unwrap_or_default();
        let fault = reads.faults.get(adapter.name).copied();
        let started = Instant::now();
        if fault.is_none() {
            // DIB-FR-BWMG: an adapter contributes the kinds it owns alone.
            items.extend(
                (adapter.items)(inputs)
                    .into_iter()
                    .filter(|i| adapter.kinds.contains(&i.kind))
                    .map(finish),
            );
        }
        reports.push(AdapterReport {
            name: adapter.name,
            duration: read + started.elapsed(),
            fault,
        });
    }
    // DIB-FR-WQQN: by group, then by kind, then the oldest first.
    items.sort_by(|a, b| {
        (a.group, a.kind, &a.since, &a.id).cmp(&(b.group, b.kind, &b.since, &b.id))
    });
    Assembled { items, reports }
}

/// DIB-FR-YAIQ: the inbox of the registered adapters.
pub fn assemble(inputs: &AdapterInputs<'_>, reads: &Reads) -> Assembled {
    assemble_with(&ADAPTERS, inputs, reads)
}
