//! The end of the sessions that no turn reads (REX-FR-KILL).

use super::script;
use super::step::SHORT_STEP;
use crate::compute::ledger::SessionRecord;
use crate::compute::manager::ComputeManager;
use crate::compute::registry::ProviderRecord;
use crate::compute::shell::{self, quote, Input};

/// REX-FR-KILL: stop and forget each session that a run left on a machine,
/// for a run that will not read it.
pub async fn end_sessions(
    manager: &ComputeManager,
    providers: &[ProviderRecord],
    records: Vec<SessionRecord>,
) {
    for record in records {
        end(manager, providers, record, false).await;
    }
}

/// REX-FR-KILL: try again each end that did not reach its machine. A session
/// whose edits are not here keeps them.
pub async fn retry_ends(
    manager: &ComputeManager,
    providers: &[ProviderRecord],
    records: Vec<SessionRecord>,
) {
    for record in records {
        let keep = record.collect_pending;
        end(manager, providers, record, keep).await;
    }
}

async fn end(
    manager: &ComputeManager,
    providers: &[ProviderRecord],
    mut record: SessionRecord,
    keep: bool,
) {
    let Some(provider) = providers.iter().find(|p| p.id == record.provider_id) else {
        // Edits wait for their provider.
        if !keep {
            let _ = manager.ledger.remove_session(&record.session);
        }
        return;
    };
    // The session of a destroyed VM ended with it.
    if provider.kind.provisions() && manager.ledger.machine(&record.machine_id).is_none() {
        let _ = manager.ledger.remove_session(&record.session);
        return;
    }
    let mut script = script::kill_session(&record.session);
    if !keep {
        script.push_str(&format!("\nrm -rf -- {}", quote(&record.dir)));
    }
    let ended = tokio::time::timeout(SHORT_STEP, async {
        let shell = manager.shell_of(&record.machine_id, provider).await?;
        shell::check(shell.as_ref(), &script, Input::None, "session end").await
    });
    // A session that did not end keeps its record, so it is tried again.
    let _ = match ended.await {
        Ok(Ok(_)) if keep => {
            record.kill_pending = false;
            manager.ledger.update_session(&record)
        }
        Ok(Ok(_)) => {
            // CPV-FR-IDLE: the VM is idle from the end of its run.
            manager.touch(&record.machine_id);
            manager.ledger.remove_session(&record.session)
        }
        _ => {
            if !keep && (!record.kill_pending || record.collect_pending) {
                manager.touch(&record.machine_id);
                record.collect_pending = false;
            }
            record.kill_pending = true;
            manager.ledger.update_session(&record)
        }
    };
}
