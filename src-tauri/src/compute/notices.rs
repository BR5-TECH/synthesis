//! What the author must hear about the VMs (CPV-FR-AGSD). A notice is computed
//! from its cause, so it ends when the cause ends.

use std::collections::BTreeMap;

use serde::Serialize;

use super::ledger::MachineRecord;
use super::manager::{ComputeManager, Orphan, ENDS_AFTER_TRIES};
use super::views::project_name;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    OrphansFound,
    OrphansDestroyed,
    DestroyFailed,
    EditsWaiting,
    /// The provider of held VMs needs a new sign-in.
    LoginRequired,
    /// CLH-FR-QMTU: a cloud host with no project, or one that is half made.
    HostUnused,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputeNotice {
    /// The same for the same cause, so that a surface shows it one time.
    pub id: String,
    pub kind: NoticeKind,
    /// The VMs, by name.
    pub names: Vec<String>,
    /// CPV-FR-RMJP: the provider, where the notice is of one provider.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    /// The project of the VM, where the notice is of one VM.
    pub project_name: String,
    /// The price of all the VMs together, where each one is known.
    pub hourly: Option<f64>,
    pub currency: String,
}

/// The notices of now. `open_projects` holds the keys of the open projects.
pub fn notices(manager: &ComputeManager, open_projects: &[String]) -> Vec<ComputeNotice> {
    let (found, destroyed) = manager.scanned_orphans();
    let mut notices = Vec::new();
    notices.extend(of_orphans(NoticeKind::OrphansFound, &found));
    notices.extend(of_orphans(NoticeKind::OrphansDestroyed, &destroyed));
    let machines = manager.ledger.read().machines;
    notices.extend(of_refused_sign_ins(manager, &machines));
    for machine in machines {
        if manager.registry.sign_ins.is_refused(&machine.provider_id) {
            // The sign-in is the one act that helps.
            continue;
        }
        if machine.end.as_ref().is_some_and(|end| end.tries >= ENDS_AFTER_TRIES) {
            notices.push(of_machine(NoticeKind::DestroyFailed, &machine));
        } else if manager.holds_edits(&machine.id)
            && !manager.is_busy(&machine.id)
            && !open_projects.contains(&machine.project_key)
        {
            notices.push(of_machine(NoticeKind::EditsWaiting, &machine));
        }
    }
    notices.extend(manager.hosts.unused((manager.now_ms)()).into_iter().map(|host| {
        ComputeNotice {
            id: notice_id(NoticeKind::HostUnused, &[host.id]),
            kind: NoticeKind::HostUnused,
            names: vec![host.name],
            provider_id: Some(host.provider_id),
            project_name: String::new(),
            hourly: Some(host.offer.hourly),
            currency: host.offer.currency,
        }
    }));
    notices
}

/// One notice for each provider that holds VMs and needs a new sign-in.
fn of_refused_sign_ins(manager: &ComputeManager, machines: &[MachineRecord]) -> Vec<ComputeNotice> {
    let mut held: BTreeMap<&str, Vec<&MachineRecord>> = BTreeMap::new();
    for machine in machines {
        if manager.registry.sign_ins.is_refused(&machine.provider_id) {
            held.entry(&machine.provider_id).or_default().push(machine);
        }
    }
    let notice = |machines: Vec<&MachineRecord>| {
        let names: Vec<String> = machines.iter().map(|m| m.id.clone()).collect();
        ComputeNotice {
            id: notice_id(NoticeKind::LoginRequired, &names),
            kind: NoticeKind::LoginRequired,
            provider_id: Some(machines[0].provider_id.clone()),
            names,
            project_name: String::new(),
            hourly: Some(machines.iter().map(|m| m.hourly).sum()),
            currency: machines[0].currency.clone(),
        }
    };
    held.into_values().map(notice).collect()
}

fn notice_id(kind: NoticeKind, names: &[String]) -> String {
    format!("{kind:?}:{}", names.join(","))
}

fn of_machine(kind: NoticeKind, machine: &MachineRecord) -> ComputeNotice {
    let names = vec![machine.id.clone()];
    ComputeNotice {
        id: notice_id(kind, &names),
        kind,
        names,
        provider_id: Some(machine.provider_id.clone()),
        project_name: project_name(&machine.project_key),
        hourly: Some(machine.hourly),
        currency: machine.currency.clone(),
    }
}

fn of_orphans(kind: NoticeKind, orphans: &[Orphan]) -> Option<ComputeNotice> {
    let mut names: Vec<String> = orphans.iter().map(|o| o.machine.name.clone()).collect();
    names.sort();
    let price_of = |orphan: &Orphan| orphan.provider.confirmed_price.clone();
    let currency = price_of(orphans.first()?).map(|price| price.currency).unwrap_or_default();
    let prices = orphans
        .iter()
        .map(|o| price_of(o).filter(|price| price.currency == currency).map(|p| p.hourly));
    Some(ComputeNotice {
        id: notice_id(kind, &names),
        kind,
        hourly: prices.sum(),
        names,
        provider_id: None,
        project_name: String::new(),
        currency,
    })
}
