//! The conversion on the open project (`HLC-hld-conversion.md` HLC-FR-RKXV,
//! HLC-FR-YSNH to HLC-FR-QHUZ): it reads the plan, the HLD, and the
//! specifications, and writes the tickets, the specifications, the HLD, and
//! the records that name the parts.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::delivery::github::edits::{apply_row, IssueChangeRow, MilestoneChangeRow, RowWrite};
use crate::delivery::source::DeliverySource;
use crate::factory::error::ERR_HLD_NOT_WRITTEN;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::ops_items::approval_of;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::settings::{change_record, project_root, read_record};
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::fs::RootFs;
use crate::logging::{log_info, log_warn, Domain, LogBuffer};
use crate::project_scope::events::EmitToProject as _;
use crate::project_settings::factory_settings::{FactorySettingsRecord, ShelfTarget};

use super::convert::{
    plan, replace_ids, Choice, HldConversion, Planned, Sources, Ticket, Unconverted,
};
use super::index::{index_of, read_files, HldIndex, HldPart};
use super::store::{self, link_key, PartDecision};
use super::HLD_INDEX_CHANGED;

/// HLC-FR-YSNH: the basis is not the one of the preview now.
pub(super) const ERR_CONVERSION_CHANGED: &str = "conversion_changed";
const OPERATION: &str = "apply_hld_conversion";

/// HLC contract surface: a ticket or a file that was not written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConversionFailure {
    pub target: String,
    pub reason: String,
}

/// HLC contract surface `HldConversionResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldConversionResult {
    pub tickets: usize,
    pub specifications: usize,
    pub hld_files: usize,
    pub failures: Vec<ConversionFailure>,
    pub unconverted: Vec<Unconverted>,
}

/// Where the tickets of the plan are written.
enum Target {
    None,
    File {
        flow_id: String,
    },
    /// The `updated_at` of each item, by id.
    Github {
        updated_at: HashMap<String, String>,
    },
}

struct Reading {
    root: RootFs,
    record: FactorySettingsRecord,
    sources: Sources,
    target: Target,
}

/// HLC-FR-QHUZ: log a refusal and return it.
fn refuse<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    operation: &str,
    error: FactoryError,
) -> FactoryError {
    log_warn(
        app,
        buffer,
        &[Domain::Backend],
        "hld conversion refused",
        crate::log_fields! { "operation" => operation, "code" => &error.code },
    );
    error
}

/// The tickets of the plan, with where they are written.
fn read_tickets<R: Runtime>(
    app: &AppHandle<R>,
    root: &RootFs,
) -> Result<(Vec<Ticket>, Target), FactoryError> {
    let source =
        crate::delivery::source::resolve_source(app).map_err(FactoryError::from_delivery)?;
    let (document, target) = match source {
        DeliverySource::None { .. } => return Ok((Vec::new(), Target::None)),
        DeliverySource::File { flow_id, .. } => {
            let document = crate::delivery::source::publish::read_valid_flow(root, &flow_id)
                .map_err(FactoryError::from_delivery)?;
            (document, Target::File { flow_id })
        }
        DeliverySource::Github { .. } => {
            let plan = crate::delivery::github::load_plan_impl(app, true)
                .map_err(FactoryError::from_delivery)?;
            let updated_at = plan.tracker.into_iter().map(|f| (f.item_id, f.updated_at)).collect();
            (plan.document, Target::Github { updated_at })
        }
    };
    let tickets = document
        .items
        .into_iter()
        .map(|item| Ticket {
            item_id: item.id,
            kind: item.kind,
            name: item.name,
            description: item.description,
            entries: item.hld.unwrap_or_default(),
        })
        .collect();
    Ok((tickets, target))
}

fn read<R: Runtime>(app: &AppHandle<R>) -> Result<Reading, FactoryError> {
    let root = project_root(app)?;
    let record = read_record(&root)?;
    let mut unreadable = Vec::new();
    let hld = read_files(&root, &record, &mut unreadable);
    if !unreadable.is_empty() {
        return Err(FactoryError::new(ERR_HLD_NOT_WRITTEN, "An HLD file cannot be read."));
    }
    // A specification that is skipped would keep an ID that the HLD loses.
    let specifications = super::specs::list_specification_links(app, &root)
        .into_iter()
        .map(|link| match root.read_text(&link.path) {
            Ok(text) => Ok((link.path, text)),
            Err(_) => {
                Err(FactoryError::new(ERR_HLD_NOT_WRITTEN, "A specification cannot be read."))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (tickets, target) = read_tickets(app, &root)?;
    let components = record.components.clone();
    let sources = Sources { hld, components, tickets, specifications };
    Ok(Reading { root, record, sources, target })
}

/// HLC-FR-RKXV: `preview_hld_conversion(choices)`. It writes nothing.
pub fn preview_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    choices: &[Choice],
) -> Result<HldConversion, FactoryError> {
    let started = Instant::now();
    let reading = read(app).map_err(|e| refuse(app, buffer, "preview_hld_conversion", e))?;
    let preview = plan(&reading.sources, choices, &BTreeSet::new()).preview;
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "hld conversion previewed",
        crate::log_fields! {
            "ids" => preview.ids.len(),
            "tickets" => preview.tickets.len(),
            "specifications" => preview.specifications.len(),
            "unconverted" => preview.unconverted.len(),
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    Ok(preview)
}

/// The number of an issue item or a milestone item.
fn number_of(item_id: &str) -> Option<u64> {
    item_id.rsplit('-').next()?.parse().ok()
}

/// The write of one ticket of a GitHub plan.
fn row_of(old: &Ticket, new: &Ticket, updated_at: &str) -> Option<RowWrite> {
    let number = number_of(&new.item_id)?;
    let title = (old.name != new.name).then(|| new.name.clone());
    let body = new.description.clone().filter(|_| old.description != new.description);
    if new.kind == Kind::Milestone {
        return Some(RowWrite::ModifyMilestone(MilestoneChangeRow {
            number,
            base_updated_at: updated_at.to_string(),
            title,
            description: body,
            ..MilestoneChangeRow::default()
        }));
    }
    // A change of the issue after the preview is refused, and lost by no write.
    let mut before = Vec::new();
    if title.is_some() {
        before.push(("title".to_string(), serde_json::json!(old.name)));
    }
    if body.is_some() {
        let text = old.description.as_deref().unwrap_or_default();
        before.push(("body".to_string(), serde_json::json!(text)));
    }
    Some(RowWrite::Modify(IssueChangeRow {
        number,
        base_updated_at: updated_at.to_string(),
        before,
        title,
        body,
        hld: (old.entries != new.entries).then(|| new.entries.clone()),
        ..IssueChangeRow::default()
    }))
}

/// Write the changed tickets of the Flow plan in one write.
fn write_flow<R: Runtime>(
    app: &AppHandle<R>,
    root: &RootFs,
    flow_id: &str,
    tickets: &[Ticket],
) -> Result<(), String> {
    let mut document =
        crate::delivery::source::publish::read_valid_flow(root, flow_id).map_err(|e| e.code)?;
    for ticket in tickets {
        let Some(item) = document.items.iter_mut().find(|i| i.id == ticket.item_id) else {
            continue;
        };
        item.name = ticket.name.clone();
        item.description = ticket.description.clone();
        item.hld = (!ticket.entries.is_empty()).then(|| ticket.entries.clone());
    }
    let body = serde_json::to_string_pretty(&document).map_err(|_| "flow_write_failed")?;
    if !crate::flow_validation::validate(&body).valid {
        return Err("flow_invalid".to_string());
    }
    crate::delivery::plan_file::save(app, &format!("{body}\n"))
        .map_err(|_| "flow_write_failed".to_string())
}

/// HLC-FR-CGTA: write the tickets. It answers the ids of the items that were
/// not written, each with its reason.
fn write_tickets<R: Runtime>(
    app: &AppHandle<R>,
    reading: &Reading,
    tickets: &[Ticket],
) -> Vec<ConversionFailure> {
    let failure = |ticket: &Ticket, reason: String| ConversionFailure {
        target: ticket.item_id.clone(),
        reason,
    };
    match &reading.target {
        _ if tickets.is_empty() => Vec::new(),
        Target::None => Vec::new(),
        Target::File { flow_id } => match write_flow(app, &reading.root, flow_id, tickets) {
            Ok(()) => Vec::new(),
            Err(reason) => tickets.iter().map(|t| failure(t, reason.clone())).collect(),
        },
        Target::Github { updated_at } => {
            let target = match crate::delivery::github::delivery_target(app) {
                Ok(target) => target,
                Err(e) => return tickets.iter().map(|t| failure(t, e.code.clone())).collect(),
            };
            let mut failures = Vec::new();
            for new in tickets {
                let old = reading.sources.tickets.iter().find(|t| t.item_id == new.item_id);
                let stamp = updated_at.get(&new.item_id);
                let row = old.zip(stamp).and_then(|(old, at)| row_of(old, new, at));
                let written = match row {
                    Some(row) => apply_row(app, &target, &row).map_err(|e| e.code),
                    None => Err("unknown_item".to_string()),
                };
                if let Err(reason) = written {
                    failures.push(failure(new, reason));
                }
            }
            failures
        }
    }
}

/// The IDs of `names` that one of `texts` holds.
fn held_in<'a>(
    texts: impl Iterator<Item = &'a str> + Clone,
    names: &BTreeMap<String, String>,
) -> Vec<String> {
    names
        .keys()
        .filter(|id| {
            let one = BTreeMap::from([((*id).clone(), String::new())]);
            texts.clone().any(|text| replace_ids(text, &one) != text)
        })
        .cloned()
        .collect()
}

fn names_of(planned: &Planned) -> BTreeMap<String, String> {
    planned
        .preview
        .ids
        .iter()
        .filter(|i| i.kind == super::convert::IdKind::Feature)
        .filter_map(|i| Some((i.id.clone(), i.name.clone()?)))
        .collect()
}

/// A part before the conversion with the part at its place after it.
struct Moved<'a> {
    old: &'a HldPart,
    new: &'a HldPart,
}

/// HLC-FR-JEWO: each part by its old name.
fn moved<'a>(old: &'a HldIndex, new: &'a HldIndex) -> BTreeMap<&'a str, Moved<'a>> {
    old.parts()
        .filter_map(|(file, part)| {
            let found = new.files.iter().find(|f| f.path == file.path)?;
            let after = found.parts.iter().find(|p| p.line == part.line)?;
            Some((part.key.as_str(), Moved { old: part, new: after }))
        })
        .collect()
}

/// The new name of the part `name`.
fn renamed(parts: &BTreeMap<&str, Moved<'_>>, name: &str) -> String {
    parts.get(name).map_or_else(|| name.to_string(), |m| m.new.key.clone())
}

/// The hash of the part `name` after the conversion, where `recorded` was its
/// text before it.
fn rehashed(parts: &BTreeMap<&str, Moved<'_>>, name: &str, recorded: &str) -> String {
    match parts.get(name) {
        Some(m) if m.old.same_text(recorded) => m.new.text_hash.clone(),
        _ => recorded.to_string(),
    }
}

/// HLC-FR-VMDK, HLC-FR-JEWO: the decisions, the last check, and the hashes of
/// the store, under the new names.
fn move_store(
    storage: &RootFs,
    parts: &BTreeMap<&str, Moved<'_>>,
    decided: &[(String, PartDecision)],
) -> Result<(), FactoryError> {
    store::update(storage, |held| {
        for decision in &mut held.decisions {
            decision.part = renamed(parts, &decision.part);
        }
        held.links = std::mem::take(&mut held.links)
            .into_iter()
            .map(|(key, hash)| match key.split_once('|') {
                Some((item, part)) => {
                    (link_key(item, &renamed(parts, part)), rehashed(parts, part, &hash))
                }
                None => (key, hash),
            })
            .collect();
        if let Some(check) = &mut held.check {
            for finding in &mut check.findings {
                finding.part = renamed(parts, &finding.part);
            }
            check.sections = std::mem::take(&mut check.sections)
                .into_iter()
                .map(|(name, hash)| {
                    let own = match parts.get(name.as_str()) {
                        Some(m) if m.old.own_hash == hash => m.new.own_hash.clone(),
                        _ => hash,
                    };
                    (renamed(parts, &name), own)
                })
                .collect();
        }
        for (name, decision) in decided {
            held.decide(name, Some(*decision));
        }
        Ok(())
    })
    .map(|_| ())
}

/// HLC-FR-JEWO: the shelf under the new names.
fn move_shelf(root: &RootFs, parts: &BTreeMap<&str, Moved<'_>>) -> Result<(), FactoryError> {
    change_record(root, |record| {
        for entry in &mut record.shelf {
            if let ShelfTarget::HldFeature { feature_id } = &mut entry.target {
                *feature_id = renamed(parts, feature_id);
            }
        }
        Ok(())
    })
}

/// The items whose approval is current.
fn approved(snapshot: &Snapshot) -> BTreeSet<String> {
    use crate::factory::orchestrator::model::ApprovalState;
    let items = snapshot.view.items.iter();
    items.filter(|i| i.approval == ApprovalState::Approved).map(|i| i.item_id.clone()).collect()
}

/// HLC-FR-JEWO: the approvals and the reviews under the new names. An approval
/// that was current gets the fingerprint of the item now.
fn move_approvals<R: Runtime>(
    app: &AppHandle<R>,
    parts: &BTreeMap<&str, Moved<'_>>,
    current: &BTreeSet<String>,
) -> Result<(), FactoryError> {
    let snapshot = Snapshot::take(app, &LiveEffects)?;
    let fingerprints: HashMap<&String, String> = current
        .iter()
        .filter_map(|id| Some((id, approval_of(&snapshot, id).ok()?.fingerprint)))
        .collect();
    let rekey = |hashes: &mut BTreeMap<String, String>| {
        *hashes = std::mem::take(hashes)
            .into_iter()
            .map(|(name, hash)| (renamed(parts, &name), rehashed(parts, &name, &hash)))
            .collect();
    };
    crate::factory::orchestrator::store::update(&snapshot.home, |state| {
        for approval in &mut state.approvals {
            rekey(&mut approval.hld_hashes);
            if let Some(fingerprint) = fingerprints.get(&approval.item_id) {
                approval.fingerprint = fingerprint.clone();
            }
        }
        for review in &mut state.reviews {
            rekey(&mut review.hld_hashes);
        }
        Ok(())
    })?;
    let store = crate::factory::orchestrator::store::load(&snapshot.home)?;
    let snapshot = snapshot.with_store(store);
    crate::factory::orchestrator::events::emit_if_changed(app, &snapshot, true);
    crate::factory::orchestrator::recompute::schedule(app);
    Ok(())
}

/// HLC-FR-YSNH: `apply_hld_conversion(choices, rejected, basis)`.
pub fn apply_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    choices: &[Choice],
    rejected: &[String],
    basis: &str,
) -> Result<HldConversionResult, FactoryError> {
    let started = Instant::now();
    let fail = |e| refuse(app, buffer, OPERATION, e);
    let reading = read(app).map_err(fail)?;
    let mut held = BTreeSet::new();
    let first = plan(&reading.sources, choices, &held);
    if first.preview.basis != basis {
        return Err(fail(FactoryError::new(
            ERR_CONVERSION_CHANGED,
            "The project changed after the preview. Read the new preview.",
        )));
    }
    crate::git::write_guard::commands::require_project_branch_write(app, OPERATION)
        .map_err(|reason| fail(FactoryError::passed_on(&reason)))?;
    // The approvals that are current before a write.
    let current = Snapshot::take(app, &LiveEffects).map(|s| approved(&s)).unwrap_or_default();
    let names = names_of(&first);

    // HLC-FR-CGTA: the tickets first, then the specifications, then the HLD.
    let mut result = HldConversionResult {
        failures: write_tickets(app, &reading, &first.tickets),
        ..HldConversionResult::default()
    };
    result.tickets = first.tickets.len() - result.failures.len();
    for failure in &result.failures {
        let old = reading.sources.tickets.iter().find(|t| t.item_id == failure.target);
        if let Some(old) = old {
            let texts = [old.name.as_str(), old.description.as_deref().unwrap_or_default()];
            let all = texts.into_iter().chain(old.entries.iter().map(String::as_str));
            held.extend(held_in(all, &names));
        }
    }
    for (path, text) in &first.specifications {
        match reading.root.write_text_atomic(path, text) {
            Ok(()) => result.specifications += 1,
            Err(_) => {
                let old = reading.sources.specifications.iter().find(|(p, _)| p == path);
                let old = old.map(|(_, t)| t.as_str()).into_iter();
                held.extend(held_in(old, &names));
                result
                    .failures
                    .push(ConversionFailure { target: path.clone(), reason: "not_written".into() });
            }
        }
    }
    // An ID that a text still holds stays in the HLD, so no link is lost.
    let last = plan(&reading.sources, choices, &held);
    let mut files = reading.sources.hld.clone();
    for (path, text) in &last.hld {
        match reading.root.write_text_atomic(path, text) {
            Ok(()) => {
                result.hld_files += 1;
                for file in files.iter_mut().filter(|(p, _)| p == path) {
                    file.1 = Some(text.clone());
                }
            }
            Err(_) => result
                .failures
                .push(ConversionFailure { target: path.clone(), reason: "not_written".into() }),
        }
    }
    result.unconverted = last.preview.unconverted.clone();

    let old_index = index_of(reading.sources.hld.clone(), &reading.record.components);
    let new_index = index_of(files, &reading.record.components);
    let parts = moved(&old_index, &new_index);
    let decided: Vec<(String, PartDecision)> = last
        .preview
        .no_ticket
        .iter()
        .map(|p| {
            let decision = match rejected.contains(&p.id) {
                true => PartDecision::Gap,
                false => PartDecision::NoTicket,
            };
            (p.name.clone(), decision)
        })
        .collect();
    move_store(&reading.root.synthesis_root(), &parts, &decided).map_err(fail)?;
    move_shelf(&reading.root, &parts).map_err(fail)?;
    // The files are converted now: an approval that cannot be moved shows as
    // changed, and the author approves it again.
    if let Err(e) = move_approvals(app, &parts, &current) {
        log_warn(
            app,
            buffer,
            &[Domain::Backend],
            "hld conversion did not move the approvals",
            crate::log_fields! { "code" => &e.code },
        );
    }
    let _ = app.emit_project(HLD_INDEX_CHANGED, serde_json::json!({}));
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "hld conversion applied",
        crate::log_fields! {
            "tickets" => result.tickets,
            "specifications" => result.specifications,
            "hld_files" => result.hld_files,
            "failures" => result.failures.len(),
            "unconverted" => result.unconverted.len(),
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    Ok(result)
}
