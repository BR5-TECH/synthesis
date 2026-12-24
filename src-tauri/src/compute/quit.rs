//! The VMs at a quit of the application (CPV-FR-HZUP, CPV-FR-MEUG). A vendor
//! bills a VM until it is deleted, and nothing deletes it while the
//! application is closed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::future::join_all;
use tauri::{AppHandle, Manager, Runtime};
#[cfg(feature = "desktop")]
use tauri_plugin_dialog::{
    DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
};

use super::ledger::{EndReason, MachineRecord};
use super::manager::{ComputeManager, MachineState};
use super::registry::ProviderRecord;
use super::views::project_name;
use crate::global_settings::GlobalSettingsStore;
use crate::logging::{self, Domain, BUFFER};

/// CPV-FR-HZUP: the time for all the deletes together.
const END_LIMIT: Duration = Duration::from_secs(10);
/// CPV-FR-MEUG: a system that shuts down gives no answer.
#[cfg(feature = "desktop")]
const ANSWER_LIMIT: Duration = Duration::from_secs(60);

#[cfg(feature = "desktop")]
const KEEP: &str = "Keep Running";
#[cfg(feature = "desktop")]
const DESTROY: &str = "Destroy";
#[cfg(feature = "desktop")]
const CANCEL: &str = "Cancel";

/// What the author decided for the VMs that are not idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Keep,
    Destroy,
}

/// The held VMs with work that a quit would lose, and that nothing ends
/// already. A quit stops the preparation of a turn, so a VM with no turn
/// session yet has none.
pub fn busy_machines(manager: &ComputeManager) -> Vec<MachineRecord> {
    let ends = |m: &MachineRecord| m.end.as_ref().is_some_and(|e| !e.reason.yields_to_a_turn());
    let machines = manager.ledger.read().machines;
    machines.into_iter().filter(|m| !ends(m) && manager.holds_work(&m.id)).collect()
}

/// CPV-FR-MEUG: the text of the question.
pub fn question(manager: &ComputeManager, busy: &[MachineRecord]) -> String {
    let lines = busy.iter().map(|machine| {
        let work = match manager.state_of(machine) {
            MachineState::RunningTurn => "a turn runs on it",
            _ => "it holds work that is not on this computer",
        };
        format!(
            "• {}, {}: {} {:.4} for each hour, {work}",
            project_name(&machine.project_key),
            machine.stream_name,
            machine.currency,
            machine.hourly,
        )
    });
    format!(
        "These VMs still have work:\n\n{}\n\nIf you keep them, their turns continue. The vendor bills each VM until you open Synthesis again, also after its turn ends. If you destroy them, that work is lost.",
        lines.collect::<Vec<_>>().join("\n")
    )
}

/// The answer of the dialog. `None` cancels the quit.
#[cfg(feature = "desktop")]
fn answer_of(result: Option<MessageDialogResult>) -> Option<Busy> {
    match result {
        // The dialog did not answer in time.
        None | Some(MessageDialogResult::Yes) => Some(Busy::Keep),
        Some(MessageDialogResult::No) => Some(Busy::Destroy),
        Some(MessageDialogResult::Custom(text)) if text == KEEP => Some(Busy::Keep),
        Some(MessageDialogResult::Custom(text)) if text == DESTROY => Some(Busy::Destroy),
        Some(_) => None,
    }
}

/// Ask about the VMs that are not idle. `None` cancels the quit. It blocks, so
/// the caller is not the main thread.
#[cfg(feature = "desktop")]
pub fn ask<R: Runtime>(app: &AppHandle<R>) -> Option<Busy> {
    /// Set while the question shows. The author can ask to quit again then.
    static ASKING: AtomicBool = AtomicBool::new(false);
    let Some(manager) = super::commands::manager(app) else { return Some(Busy::Keep) };
    let busy = busy_machines(&manager);
    if busy.is_empty() {
        return Some(Busy::Keep);
    }
    if ASKING.swap(true, Ordering::SeqCst) {
        return None;
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    app.dialog()
        .message(question(&manager, &busy))
        .title("Remote VMs still have work")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            KEEP.to_string(),
            DESTROY.to_string(),
            CANCEL.to_string(),
        ))
        .show_with_result(move |result| {
            let _ = sender.send(result);
        });
    let answer = answer_of(receiver.recv_timeout(ANSWER_LIMIT).ok());
    ASKING.store(false, Ordering::SeqCst);
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "compute quit question answered",
        crate::log_fields! { "machines" => busy.len(), "answer" => format!("{answer:?}") },
    );
    answer
}

/// The service of a remote environment asks nobody: a VM with work stays.
#[cfg(not(feature = "desktop"))]
pub fn ask<R: Runtime>(_app: &AppHandle<R>) -> Option<Busy> {
    Some(Busy::Keep)
}

/// Destroy each VM with no work, and the others too where the author said so. What the
/// vendor does not confirm in time keeps its mark for the next start.
pub async fn end_machines(
    manager: &ComputeManager,
    providers: &[ProviderRecord],
    busy: Busy,
    limit: Duration,
) {
    let mut ending = Vec::new();
    for machine in manager.ledger.read().machines {
        let reason = match (manager.holds_work(&machine.id), busy) {
            // It is of no use to the next start.
            (false, _) if !machine.ready => EndReason::Unusable,
            (false, _) => EndReason::Quit,
            (true, Busy::Destroy) => EndReason::Author,
            (true, Busy::Keep) => continue,
        };
        // Marked first, so that the time limit loses none.
        let _ = manager.request_end(&machine.id, reason);
        ending.push((machine, reason));
    }
    let all = join_all(ending.iter().map(|(machine, reason)| async move {
        let provider = providers.iter().find(|p| p.id == machine.provider_id);
        let adapter = provider.and_then(|provider| manager.registry.adapter(provider).ok());
        if let Some(adapter) = adapter {
            let _ = manager.end(&machine.id, *reason, adapter).await;
        }
    }));
    let _ = tokio::time::timeout(limit, all).await;
}

/// The step of a quit that acts on the VMs. Each path to the exit calls it, and
/// only the first call of a process does it.
pub fn before_exit<R: Runtime>(app: &AppHandle<R>, busy: Busy) {
    static DONE: AtomicBool = AtomicBool::new(false);
    let Some(manager) = super::commands::manager(app) else { return };
    if manager.ledger.read().machines.is_empty() || DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    let providers = app
        .try_state::<GlobalSettingsStore>()
        .and_then(|store| manager.registry.list(&store).ok())
        .unwrap_or_default();
    let ending = manager.clone();
    // A thread of its own, because this can be a thread of the runtime.
    let ended = crate::project_scope::context::thread_spawn(move || {
        tauri::async_runtime::block_on(end_machines(&ending, &providers, busy, END_LIMIT));
    })
    .join();
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "compute machines at the quit",
        crate::log_fields! {
            "left" => manager.ledger.read().machines.len(),
            "ended" => ended.is_ok(),
        },
    );
}

#[cfg(all(test, feature = "desktop"))]
mod tests {
    use super::*;

    // CPV-FR-MEUG: no answer keeps the VMs, and a closed dialog cancels.
    #[test]
    fn each_answer_of_the_dialog_has_one_meaning() {
        use MessageDialogResult::{Cancel, Custom, No, Yes};
        for (name, result, expected) in [
            ("no answer", None, Some(Busy::Keep)),
            ("keep", Some(Yes), Some(Busy::Keep)),
            ("keep by its text", Some(Custom(KEEP.into())), Some(Busy::Keep)),
            ("destroy", Some(No), Some(Busy::Destroy)),
            ("destroy by its text", Some(Custom(DESTROY.into())), Some(Busy::Destroy)),
            ("cancel", Some(Cancel), None),
            ("cancel by its text", Some(Custom(CANCEL.into())), None),
        ] {
            assert_eq!(answer_of(result), expected, "{name}");
        }
    }
}
