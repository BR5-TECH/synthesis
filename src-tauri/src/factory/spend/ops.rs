//! The operations of spend and limits (`SPL-spend-and-limits.md`):
//! `load_factory_spend`, `set_factory_limit`, the in-process `record_spend`,
//! the cost gate, and `"factory spend changed"`.

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::factory::error::ERR_LIMIT_SCOPE_UNSUPPORTED;
use crate::factory::orchestrator::model::PauseReason;
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::store::{home, update, FactoryHome};
use crate::factory::settings::{project_root, read_record};
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::logging::LogBuffer;
use crate::project_scope::events::EmitToProject as _;
use crate::project_settings::factory_settings::{
    limit_error, save_factory_settings_to, FactoryLimit, FactorySaveError,
};

use super::ledger::{append, read_records};
use super::model::{reached_scopes, spend_of, Spend, SpendLimit, SpendRecord, SpendScope};

/// SPL-FR-FAEL: `"factory spend changed"`, payload `{ scopes }`.
pub const FACTORY_SPEND_CHANGED: &str = "factory-spend-changed";

#[derive(Clone, Serialize)]
struct SpendChanged {
    scopes: Vec<SpendScope>,
}

fn emit_spend_changed<R: Runtime>(app: &AppHandle<R>, scopes: Vec<SpendScope>) {
    let _ = app.emit_project(FACTORY_SPEND_CHANGED, SpendChanged { scopes });
}

/// SPL-FR-TNGS, SPL-FR-HYLY: `load_factory_spend(scope)`. It reads the records
/// on disk and the limits of the settings, and needs no network request.
pub fn load_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    scope: SpendScope,
) -> Result<Spend, FactoryError> {
    let op = Op::start(app, buffer, "load_factory_spend");
    let run = || {
        let root = project_root(app)?;
        let home = home(app)?;
        let settings = read_record(&root)?;
        Ok(spend_of(&read_records(&home), &scope, &settings.limits))
    };
    let spend = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "scope" => scope.kind(),
        "runs" => spend.runs,
        "runs_without_money" => spend.runs_without_money,
        "reached" => spend.reached,
    });
    Ok(spend)
}

/// SPL-FR-NYMY: a pause whose reason is `cost_gate` ends where no scope with a
/// limit is reached. Answers whether it ended.
fn clear_cost_gate(
    home: &FactoryHome,
    records: &[SpendRecord],
    limits: &[FactoryLimit],
) -> Result<bool, FactoryError> {
    if !reached_scopes(records, limits).is_empty() {
        return Ok(false);
    }
    update(home, |state| {
        if state.pause.as_ref().is_some_and(|p| p.reason == PauseReason::CostGate) {
            state.pause = None;
            return Ok(true);
        }
        Ok(false)
    })
}

/// SPL-FR-OPOU, SPL-FR-NYMY: `set_factory_limit(scope, limit)`.
pub fn set_limit_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    scope: SpendScope,
    limit: Option<SpendLimit>,
) -> Result<Spend, FactoryError> {
    let op = Op::start(app, buffer, "set_factory_limit");
    let run = || {
        let root = project_root(app)?;
        let home = home(app)?;
        let limit_scope = scope.limit_scope().ok_or_else(|| {
            FactoryError::new(ERR_LIMIT_SCOPE_UNSUPPORTED, "The project scope takes no limit.")
        })?;
        if let SpendScope::Milestone { item_id } = &scope {
            let plan = crate::factory::orchestrator::plan::read_plan(app)?;
            if !plan.item(item_id).is_some_and(|i| i.kind == Kind::Milestone) {
                return Err(FactoryError::unknown_item());
            }
        }
        let mut record = read_record(&root)?;
        record.limits.retain(|l| l.scope != limit_scope);
        if let Some(limit) = &limit {
            let stored = FactoryLimit {
                scope: limit_scope.clone(),
                money: limit.money,
                tokens: limit.tokens,
            };
            if let Some(code) = limit_error(&stored) {
                return Err(FactoryError::new(code, "The limit is not valid."));
            }
            record.limits.push(stored);
        }
        save_factory_settings_to(&root, &record).map_err(|e| match e {
            FactorySaveError::Invalid(r) => FactoryError::settings_invalid(r.key, r.message),
            FactorySaveError::Store(cause) => FactoryError::store(&cause),
        })?;
        let records = read_records(&home);
        let resumed = clear_cost_gate(&home, &records, &record.limits)?;
        Ok((spend_of(&records, &scope, &record.limits), resumed))
    };
    let (spend, resumed) = run().map_err(|e| op.refuse(e))?;
    emit_spend_changed(app, vec![scope.clone()]);
    // FOR-FR-KOML, DIB-FR-NVLC: a limit changes the gated items and the
    // inbox, so the orchestrator computes them again.
    crate::factory::orchestrator::recompute::schedule(app);
    op.done(crate::log_fields! {
        "scope" => scope.kind(),
        "removed" => limit.is_none(),
        "reached" => spend.reached,
        "cost_gate_cleared" => resumed,
    });
    Ok(spend)
}

/// SPL-FR-VTQE, SPL-FR-QAOP, SPL-FR-VSIM, SPL-FR-FAEL: in-process
/// `record_spend(record)`. It appends the record, checks the cost gate, and
/// emits the scopes that changed. Answers whether the cost gate paused the
/// Factory.
pub fn record_spend<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    record: SpendRecord,
) -> Result<bool, FactoryError> {
    let op = Op::start(app, buffer, "record_spend");
    let run = || {
        let root = project_root(app)?;
        let home = home(app)?;
        append(&home, &record)?;
        let settings = read_record(&root)?;
        let records = read_records(&home);
        let scopes = record.limit_scopes();
        let reached = scopes.iter().any(|s| spend_of(&records, s, &settings.limits).reached);
        // SPL-FR-VSIM: at the first limit reached, new runs pause. The runs
        // in flight continue.
        let paused = reached
            && crate::factory::orchestrator::ops_control::set_pause(app, PauseReason::CostGate)?;
        Ok((scopes, paused, reached))
    };
    let (mut scopes, paused, reached) = run().map_err(|e| op.refuse(e))?;
    scopes.insert(0, SpendScope::Project);
    emit_spend_changed(app, scopes);
    // SPL-FR-VSIM: a reached limit gates items also where another reason
    // paused the Factory first.
    if reached {
        crate::factory::orchestrator::recompute::schedule(app);
    }
    op.done(crate::log_fields! {
        "turn" => record.turn.as_str(),
        "input" => record.input,
        "output" => record.output,
        "money" => record.money.is_some(),
        "cost_gate" => paused,
    });
    Ok(paused)
}
