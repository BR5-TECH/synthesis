//! The life of a cloud host, over the second provider (CLH-FR-ICXF ..
//! CLH-FR-MCDX).

use std::sync::atomic::Ordering;

use super::host_offers::{one_provider, sell};
use super::world::{world, World, CLOCK, MINUTE};
use crate::compute::commands::{
    list_compute_providers, remove_provider, save_provider, ComputeState,
};
use crate::compute::hosts::life::Woken;
use crate::compute::hosts::{HostRecord, HostState, Hosts, Need, Offer};
use crate::compute::notices::{notices, NoticeKind};
use crate::compute::provider::{Power, VendorMachine, LABEL_HOST, LABEL_HOST_OWNER, LABEL_OWNER};
use crate::compute::quit::busy_machines;
use crate::compute::registry::{ProviderInput, ProviderKind, ProviderRecord, SshAuth};
use crate::compute::{
    host_keys, ERR_CANCELLED, ERR_CAPACITY, ERR_LOGIN, ERR_MACHINE_DESTROYED, ERR_PROVIDER_INVALID,
    ERR_PROVIDER_IN_USE, ERR_SETUP, ERR_SPEND, ERR_STORE,
};
use crate::environment::laptop::cloud::make_with;
use crate::environment::laptop::reach::Failure;
use crate::global_settings::GlobalSettingsStore;

struct Place {
    world: World,
    settings: GlobalSettingsStore,
}

/// A provider of `kind` that sells two types for one price.
fn place(kind: ProviderKind) -> Place {
    let mut world = world();
    // No result depends on the time that a try takes.
    world.manager.timing.ssh_limit = std::time::Duration::from_secs(20);
    sell(&world, &["cx33", "cx43"]);
    let location = if kind == ProviderKind::Aws { "us-east-1" } else { "fsn1" };
    let provider = ProviderRecord { kind, location: location.to_string(), ..one_provider() };
    let settings = GlobalSettingsStore::in_memory();
    settings.save_compute_providers(vec![provider]).unwrap();
    Place { world, settings }
}

impl Place {
    fn hosts(&self) -> &Hosts {
        &self.world.manager.hosts
    }

    async fn offers(&self, disk_gb: u32) -> Vec<Offer> {
        let providers = self.settings.load_compute_providers().unwrap();
        let area = providers[0].kind.facts().unwrap().area_of(&providers[0].location).unwrap();
        let need =
            Need { cpus: 1, memory_gb: 1, disk_gb, area: area.to_string(), ..Default::default() };
        self.world.manager.host_offers(&providers[..1], &need, None).await.remove(0).offers
    }

    async fn begin(&self) -> HostRecord {
        let offer = self.offers(80).await.remove(0);
        self.world.manager.begin_host(&self.settings, "cp-1", offer, " Box ").await.unwrap()
    }

    async fn made(&self) -> HostRecord {
        let host = self.begin().await;
        self.world.manager.build_host(&self.settings, &host.id).await.unwrap();
        self.world.manager.finish_host(&host.id, "env-1").unwrap()
    }

    fn state(&self, id: &str) -> HostState {
        self.hosts().state(&self.hosts().get(id).unwrap())
    }

    fn vm(&self) -> VendorMachine {
        self.world.provider.machines.lock().unwrap()[0].clone()
    }

    fn set_power(&self, power: Power) {
        self.world.provider.machines.lock().unwrap()[0].power = power;
    }

    fn fail(&self, operation: &'static str, code: &'static str) {
        self.world.provider.fails.lock().unwrap().push((operation, code));
    }

    fn ssh_host(&self, host: &HostRecord) -> Option<ProviderRecord> {
        let records = self.settings.load_compute_providers().unwrap();
        records.into_iter().find(|record| record.id == host.ssh_host())
    }
}

fn labels(vm: &VendorMachine) -> Vec<&str> {
    vm.labels.keys().map(String::as_str).collect()
}

// CLH-FR-PUTC, CLH-FR-ICXF, CLH-FR-ESOH, CLH-FR-BLBQ, CLH-FR-KUXD, CLH-FR-EHCZ,
// CLH-FR-XNHI, CLH-FR-DKQG, CPV-FR-IDEQ: a host of each kind is recorded before the vendor
// makes it, gets its user, and then no rule for the VMs of runs reads it.
#[tokio::test]
async fn a_host_of_each_kind_outlives_each_rule_for_runs() {
    for kind in ProviderKind::all_facts().into_iter().map(|facts| facts.kind) {
        let place = place(kind);
        let manager = &place.world.manager;
        let host = place.made().await;
        assert_eq!((host.name.as_str(), place.state(&host.id)), ("Box", HostState::Running));
        assert!(manager.ledger.read().machines.is_empty(), "{kind:?}");

        let vm = place.vm();
        assert_eq!((&vm.name, labels(&vm)), (&host.id, vec![LABEL_HOST, LABEL_HOST_OWNER]));
        assert!(!host.id.starts_with("synth-"), "the name of a VM of a run");
        let user_data = place.world.provider.user_data.lock().unwrap()[0].clone();
        assert!(user_data.contains("ssh_keys:") && user_data.contains("synthesis/born"));
        assert!(!user_data.contains("watchdog"), "{user_data}");
        let scripts = place.world.shell.scripts.lock().unwrap().clone();
        let at = |text: &str| scripts.iter().position(|script| script.contains(text)).unwrap();
        assert!(at("ssh-keygen") < at("useradd") && at("useradd") < at("PermitRootLogin no"));
        let stops = kind == ProviderKind::Aws;
        let timer =
            if stops { "enable --now synthesis-idle" } else { "disable --now synthesis-idle" };
        assert!(scripts[at("useradd")].contains(timer), "{kind:?}");
        assert_eq!((host.idle_stop, host.offer.stops_when_idle), (stops, stops));

        let ssh_host = place.ssh_host(&host).unwrap();
        // CPV-FR-ROTA: the injected key serves the first connection alone.
        let shown = place.world.connector.targets.lock().unwrap().clone();
        let (first, last) = (&shown[0].1, &shown[shown.len() - 1].1);
        assert!(first.is_some() && first != last);
        assert_eq!(*last, ssh_host.host_fingerprint);
        assert_eq!((ssh_host.auth, ssh_host.user.as_str()), (SshAuth::StoredKey, "synthesis"));
        for refused in [
            remove_provider(manager, &place.settings, &ssh_host.id),
            host_keys::confirm(manager, &place.settings, &ssh_host.id, "SHA256:x").map(|_| ()),
            save_provider(
                manager,
                &place.settings,
                ProviderInput { id: Some(ssh_host.id.clone()), ..Default::default() },
                None,
            )
            .await
            .map(|_| ()),
        ] {
            assert_eq!(refused.unwrap_err().code, ERR_PROVIDER_IN_USE);
        }

        CLOCK.fetch_add(48 * 60 * MINUTE, Ordering::SeqCst);
        let providers = place.settings.load_compute_providers().unwrap();
        manager.settle_after_start();
        assert!(manager.orphans(&providers).await.is_empty(), "{kind:?}");
        manager.sweep(&providers).await;
        manager.reap(&providers).await;
        assert!(busy_machines(manager).is_empty());
        assert!(manager
            .may_provision(&ProviderRecord { max_machines: 1, ..super::world::record() })
            .is_ok());
        assert!(place.world.provider.destroyed.lock().unwrap().is_empty(), "{kind:?}");

        // CLH-FR-DKQG.
        let logged = crate::logging::BUFFER.query(&Default::default(), None, 5000).unwrap();
        let logged = serde_json::to_string(&logged.records).unwrap();
        assert!(logged.contains("cloud host operation") && logged.contains("set_up"));
        for secret in [host.id.as_str(), "Box", "192.0.2.1", "ssh-ed25519"] {
            assert!(!logged.contains(secret), "{secret}");
        }
    }
}

// CLH-FR-BUPP, CLH-FR-ICXF, CLH-FR-AHML: a creation that fails, or that the author
// cancels, deletes its VM, its key, and its SSH host. With no durable store there is
// no VM at all.
#[tokio::test]
async fn a_creation_that_fails_leaves_nothing() {
    for (name, code) in [
        ("setup", ERR_SETUP),
        ("cancel", ERR_CANCELLED),
        ("refused", ERR_LOGIN),
        // The vendor made the VM, and its answer was lost.
        ("no answer", ERR_LOGIN),
        ("install", ERR_SETUP),
        ("cancel of the install", ERR_CANCELLED),
    ] {
        let place = place(ProviderKind::Hetzner);
        let manager = &place.world.manager;
        let host = place.begin().await;
        match name {
            "setup" => place.world.shell.answers.lock().unwrap().push(("useradd", "no useradd", 1)),
            "cancel" => manager.hosts.cancel_signal(&host.id).cancel(),
            "refused" => place.fail("provision", ERR_LOGIN),
            "no answer" => place.fail("answer", ERR_LOGIN),
            _ => {}
        }
        let install = |_| async {
            if name == "install" {
                return Err(Failure::new(ERR_SETUP, "No service.", true));
            }
            manager.hosts.cancel_signal(&host.id).cancel();
            std::future::pending().await
        };
        let delete = || async {
            let made = place.world.provider.machines.lock().unwrap().len();
            assert_eq!(made, usize::from(name != "refused"), "{name}");
            Ok(manager.delete_host(&place.settings, &host.id).await?)
        };
        let made = make_with(manager, &place.settings, &host.id, install, delete).await;
        assert_eq!(made.err().map(|failure| failure.code).as_deref(), Some(code), "{name}");
        assert!(place.world.provider.machines.lock().unwrap().is_empty(), "{name}");
        assert!(manager.hosts.views().is_empty() && place.ssh_host(&host).is_none(), "{name}");
        assert!(manager.registry.secret(&host.ssh_host()).is_err(), "{name}");
    }

    // A delete that the vendor refuses keeps the record, and the author reads it.
    let refused = place(ProviderKind::Hetzner);
    let manager = &refused.world.manager;
    let host = refused.begin().await;
    let install = |_| async { Err(Failure::new(ERR_SETUP, "No service.", true)) };
    let delete = || async { Err(Failure::new(ERR_LOGIN, "x", true)) };
    let made = make_with(manager, &refused.settings, &host.id, install, delete).await;
    assert!(made.unwrap_err().message.contains("The VM is not deleted yet"));
    assert!(manager.hosts.find(&host.id).is_some());

    let mut place = place(ProviderKind::Hetzner);
    let offer = place.offers(1).await.remove(0);
    place.world.manager.hosts = Hosts::not_durable();
    let begun = place.world.manager.begin_host(&place.settings, "cp-1", offer, "Box").await;
    assert_eq!(begun.unwrap_err().code, ERR_STORE);
}

// CLH-FR-BUPP, CLH-FR-ICXF: the record of a creation that the end of the
// application broke off says so, and the creation goes on with the same VM. Two
// applications with one folder lose no record.
#[tokio::test]
async fn a_broken_creation_goes_on_with_its_vm() {
    let folder = tempfile::tempdir().unwrap();
    let dir = folder.path().canonicalize().unwrap();
    let mut place = place(ProviderKind::Hetzner);
    place.world.manager.hosts = Hosts::open(&dir).unwrap();
    let host = place.begin().await;
    let other = Hosts::open(&dir).unwrap();
    {
        let _work = place.world.manager.creates_host(&host.id);
        assert_eq!(other.state(&other.get(&host.id).unwrap()), HostState::Creating);
    }
    // The answer of the create call is lost, and then the application ends in the
    // setup, where the user of the service is not there yet.
    place.fail("answer", ERR_LOGIN);
    place.world.manager.build_host(&place.settings, &host.id).await.unwrap_err();
    assert_eq!(other.get(&host.id).unwrap().vendor_id, None);
    place.world.shell.answers.lock().unwrap().push(("useradd", "", 1));
    place.world.manager.build_host(&place.settings, &host.id).await.unwrap_err();
    assert_eq!(other.state(&other.get(&host.id).unwrap()), HostState::Incomplete);
    // CLH-FR-QMTU: nobody waits for it any more, and it costs.
    assert_eq!(other.unused(0).len(), 1);
    other
        .change(|data| data.hosts.push(HostRecord { id: "x".into(), ..Default::default() }))
        .unwrap();

    place.world.shell.answers.lock().unwrap().clear();
    place.world.manager.hosts = Hosts::open(&dir).unwrap();
    place.world.manager.build_host(&place.settings, &host.id).await.unwrap();
    place.world.manager.finish_host(&host.id, "env-1").unwrap();
    assert_eq!(place.world.provider.creates.lock().unwrap().len(), 1);
    let ids: Vec<String> = other.read().hosts.into_iter().map(|host| host.id).collect();
    assert_eq!(ids, [host.id.clone(), "x".to_string()]);
    assert_eq!(other.of_environment("env-1").map(|host| host.id), Some(host.id));

    std::fs::write(dir.join("compute-hosts.json"), "{").unwrap();
    assert!(other.read().hosts.is_empty());
    std::fs::write(dir.join("compute-hosts.json"), "[").unwrap();
    assert!(other.read().hosts.is_empty());
    let kept = std::fs::read_dir(&dir).unwrap().flatten().filter(|entry| {
        entry.file_name().to_string_lossy().ends_with("compute-hosts.damaged.json")
    });
    assert_eq!(kept.count(), 2, "each damaged store is kept");
    // A store that cannot be read is no reason to say that a VM is deleted.
    std::fs::remove_file(dir.join("compute-hosts.json")).unwrap();
    std::fs::create_dir(dir.join("compute-hosts.json")).unwrap();
    assert!(place.world.manager.delete_host(&place.settings, "x").await.is_err());
}

// CLH-FR-RSKV, CLH-FR-ZPXJ, CLH-FR-PFCG: a stopped VM starts, and the SSH host has
// its new address. A VM that is gone gets no new one. Where the vendor does not
// answer, a VM that ran can still be reached.
#[tokio::test]
async fn a_host_is_awake_before_a_connection() {
    let place = place(ProviderKind::Aws);
    let manager = &place.world.manager;
    let host = place.made().await;
    let wake = || async {
        let started = std::sync::atomic::AtomicBool::new(false);
        let starting = || started.store(true, Ordering::SeqCst);
        let woken = manager.wake_host(&place.settings, &host.id, &starting).await;
        (woken.map_err(|error| error.code), started.into_inner())
    };
    let let_in = place.world.provider.let_in.lock().unwrap().len();
    assert_eq!(wake().await, (Ok(Woken::Ready), false));
    assert_eq!(place.world.provider.let_in.lock().unwrap().len(), let_in + 1);

    place.set_power(Power::Stopped);
    *place.world.provider.next_address.lock().unwrap() = Some("192.0.2.9".to_string());
    // The SSH server answers some time after the start.
    place.world.connector.refusals.store(2, Ordering::SeqCst);
    assert_eq!(wake().await, (Ok(Woken::Ready), true));
    assert_eq!(place.ssh_host(&host).unwrap().host, "192.0.2.9");
    let target = place.world.connector.targets.lock().unwrap().last().cloned().unwrap();
    assert_eq!(target, ("192.0.2.9".to_string(), host.host_fingerprint.clone()));

    place.fail("status", ERR_LOGIN);
    let (woken, started) = wake().await;
    assert!(matches!(woken, Ok(Woken::NotKnown(error)) if error.code == ERR_LOGIN) && !started);

    place.set_power(Power::Stopped);
    for code in [ERR_CAPACITY, ERR_LOGIN] {
        place.fail("start", code);
        assert_eq!(wake().await, (Err(code), true));
    }
    place.world.provider.machines.lock().unwrap().clear();
    assert_eq!(wake().await, (Err(ERR_MACHINE_DESTROYED), false));
    assert_eq!(place.state(&host.id), HostState::Gone);
    assert_eq!(place.world.provider.creates.lock().unwrap().len(), 1);
    assert!(manager.is_host_gone(&place.settings, &host.id).await.unwrap());
    manager.forget_host(&place.settings, &host.id).unwrap();
    assert!(manager.hosts.views().is_empty() && place.ssh_host(&host).is_none());
}

// CLH-FR-ZLJS, CLH-FR-YNAF: the VM stops, changes, and starts. After a failure it
// has its earlier size, and keeps only a disk that is larger already.
#[tokio::test]
async fn a_change_of_the_size_starts_the_vm_again_in_each_case() {
    let (small, large) = (("cx33", None), ("cx43", Some(100)));
    for (name, fails, code, calls, held) in [
        ("good", vec![], None, vec![large], ("cx43", 100)),
        (
            "no change",
            vec![("resize", ERR_CAPACITY)],
            Some(ERR_CAPACITY),
            vec![large, small],
            ("cx33", 80),
        ),
        (
            "no start",
            vec![("start", ERR_CAPACITY)],
            Some(ERR_CAPACITY),
            vec![large, small],
            ("cx33", 100),
        ),
        (
            "no way back",
            vec![("start", ERR_CAPACITY)],
            Some(ERR_CAPACITY),
            vec![large, small],
            ("cx43", 100),
        ),
        (
            "no stop",
            vec![("stop", ERR_LOGIN), ("stop", ERR_LOGIN)],
            Some(ERR_LOGIN),
            vec![],
            ("cx33", 80),
        ),
    ] {
        let place = place(ProviderKind::Aws);
        let manager = &place.world.manager;
        let host = place.made().await;
        let offer = place.offers(100).await.remove(1);
        for (operation, code) in fails {
            place.fail(operation, code);
        }
        if name == "no way back" {
            // The first change succeeds, and the second one fails.
            place.world.provider.refuses_second_resize.store(true, Ordering::SeqCst);
        }
        let done = manager.resize_host(&place.settings, &host.id, offer).await;
        assert_eq!(done.err().map(|error| error.code), code, "{name}");
        let asked: Vec<_> = place.world.provider.resizes.lock().unwrap().clone();
        let asked: Vec<_> = asked.iter().map(|r| (&*r.server_type, r.disk_gb)).collect();
        assert_eq!(asked, calls, "{name}");
        let now = manager.hosts.get(&host.id).unwrap();
        assert_eq!((&*now.offer.server_type, now.offer.disk_gb), held, "{name}");
        assert_eq!((now.resizing, place.vm().power), (None, Power::Running), "{name}");
    }

    let place = place(ProviderKind::Aws);
    let host = place.made().await;
    let good = place.offers(100).await.remove(1);
    for (offer, code) in [
        (Offer { architecture: "arm64".to_string(), ..good.clone() }, ERR_PROVIDER_INVALID),
        (Offer { location: "ash".to_string(), ..good.clone() }, ERR_PROVIDER_INVALID),
        (Offer { disk_gb: 40, ..good.clone() }, ERR_PROVIDER_INVALID),
        (Offer { hourly: 0.001, ..good }, ERR_SPEND),
    ] {
        let refused = place.world.manager.resize_host(&place.settings, &host.id, offer).await;
        assert_eq!(refused.unwrap_err().code, code);
    }
    assert!(place.world.provider.resizes.lock().unwrap().is_empty());
    assert_eq!(place.vm().power, Power::Running);
}

// CLH-FR-NVHE: a stop cuts the power of a VM that does not hear it,
// and the state says since when it is off. The author turns the stop of an idle VM
// on and off, also while the VM is off, and only where that costs less.
#[tokio::test]
async fn the_author_stops_a_host_and_sets_its_idle_stop() {
    let place = place(ProviderKind::Aws);
    let manager = &place.world.manager;
    let host = place.made().await;
    let switched = || {
        let scripts = place.world.shell.scripts.lock().unwrap().clone();
        let of = |script: &String| script.starts_with("sudo -n systemctl").then(|| script.clone());
        scripts.iter().filter_map(of).collect::<Vec<_>>()
    };
    let set = |on| manager.set_host_idle_stop(&place.settings, &host.id, on);
    set(false).await.unwrap();
    assert_eq!(switched(), ["sudo -n systemctl disable --now synthesis-idle.timer"]);

    place.world.provider.hears_no_stop.store(true, Ordering::SeqCst);
    manager.stop_host(&place.settings, &host.id).await.unwrap();
    let view = manager.hosts.views().remove(0);
    assert_eq!((view.state, view.stopped_at), (HostState::Stopped, Some((manager.now_ms)())));
    set(true).await.unwrap();
    assert_eq!(switched().len(), 1, "the VM is off");
    manager.start_host(&place.settings, &host.id).await.unwrap();
    assert_eq!(switched()[1..], ["sudo -n systemctl enable --now synthesis-idle.timer"]);
    let view = manager.hosts.views().remove(0);
    assert_eq!((view.state, view.stopped_at, view.idle_stop), (HostState::Running, None, true));

    let full = self::place(ProviderKind::Hetzner);
    let host = full.made().await;
    let refused = full.world.manager.set_host_idle_stop(&full.settings, &host.id, true).await;
    assert_eq!(refused.unwrap_err().code, ERR_PROVIDER_INVALID);
}

// CLH-FR-AHML, CLH-FR-MCDX, CPV-FR-GLVI: a delete that the vendor refuses is tried
// again by the timer. Until then the provider stays, and a new token must reach the
// VM.
#[tokio::test]
async fn a_delete_is_tried_until_the_vendor_confirms_it() {
    let place = place(ProviderKind::Hetzner);
    let manager = &place.world.manager;
    let host = place.made().await;
    let removed = || remove_provider(manager, &place.settings, "cp-1").map_err(|e| e.code);
    let new_token = || {
        let input = ProviderInput {
            id: Some("cp-1".to_string()),
            label: "Fake".to_string(),
            kind: ProviderKind::Hetzner,
            secret: Some("t-2".to_string()),
            ..Default::default()
        };
        save_provider(manager, &place.settings, input, None)
    };
    assert_eq!(removed(), Err(ERR_PROVIDER_IN_USE));
    let held = std::mem::take(&mut *place.world.provider.machines.lock().unwrap());
    assert_eq!(new_token().await.unwrap_err().code, ERR_PROVIDER_IN_USE);
    *place.world.provider.machines.lock().unwrap() = held;
    new_token().await.unwrap();

    *place.world.provider.refuses.lock().unwrap() = Some(ERR_LOGIN);
    let refused = manager.delete_host(&place.settings, &host.id).await.unwrap_err();
    assert_eq!(refused.code, ERR_LOGIN);
    manager.tick_hosts(&place.settings).await;
    let view = manager.hosts.views().remove(0);
    assert_eq!(view.state, HostState::Deleting);
    assert_eq!(view.failure.map(|failure| failure.code).as_deref(), Some(ERR_LOGIN));
    assert_eq!(removed(), Err(ERR_PROVIDER_IN_USE));
    let woken = manager.wake_host(&place.settings, &host.id, &|| {}).await;
    assert_eq!(woken.unwrap_err().code, ERR_MACHINE_DESTROYED, "nothing starts it again");

    *place.world.provider.refuses.lock().unwrap() = None;
    manager.tick_hosts(&place.settings).await;
    assert!(manager.hosts.views().is_empty() && place.ssh_host(&host).is_none());
    assert_eq!(removed(), Ok(()));
}

// CLH-FR-RXVQ: a VM of this installation with no record is shown with its price,
// and only the author deletes it. A VM of another installation is not shown.
#[tokio::test]
async fn a_vm_with_no_record_is_shown_and_not_deleted() {
    let place = place(ProviderKind::Hetzner);
    let manager = &place.world.manager;
    let known = place.made().await;
    let stray = |name: &str, label: &str, owner: &str| VendorMachine {
        vendor_id: format!("id-{name}"),
        name: name.to_string(),
        power: Power::Running,
        labels: [(LABEL_HOST, name), (label, owner)]
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .into(),
        server_type: Some("cx43".to_string()),
        location: Some("fsn1".to_string()),
        ..Default::default()
    };
    let owner = manager.ledger.owner.clone();
    place.world.provider.machines.lock().unwrap().extend([
        stray("lost", LABEL_HOST_OWNER, &owner),
        stray("theirs", LABEL_HOST_OWNER, "other"),
        stray("of-no-one", LABEL_OWNER, &owner),
    ]);
    let providers = place.settings.load_compute_providers().unwrap();
    manager.scan_hosts(&providers).await;
    let shown: Vec<_> = manager
        .hosts
        .views()
        .into_iter()
        .map(|host| (host.id, host.unrecorded, host.offer.hourly))
        .collect();
    assert_eq!(shown, [(known.id.clone(), false, 0.012), ("lost".to_string(), true, 0.012)]);
    // A provider that does not answer hides nothing.
    for _ in 0..5 {
        place.fail("list", ERR_LOGIN);
    }
    assert!(!manager.scan_hosts(&providers).await);
    assert_eq!(manager.hosts.views().len(), 2);
    assert!(place.world.provider.destroyed.lock().unwrap().is_empty());
    manager.delete_host(&place.settings, "lost").await.unwrap();
    assert_eq!(*place.world.provider.destroyed.lock().unwrap(), ["id-lost"]);
    assert_eq!(manager.hosts.views().len(), 1);
}

// CLH-FR-RXVQ, CLH-FR-BUPP: the answer to the create call is lost, and the vendor does
// not list the VM yet. The timer looks again, so the VM does not cost with nobody
// knowing.
#[tokio::test]
async fn a_vm_that_the_vendor_lists_late_is_shown() {
    let place = place(ProviderKind::Hetzner);
    let manager = &place.world.manager;
    let now = || (manager.now_ms)();
    assert!(manager.hosts.take_scan(now()) && !manager.hosts.take_scan(now()));
    let host = place.begin().await;
    place.fail("answer", ERR_LOGIN);
    manager.build_host(&place.settings, &host.id).await.unwrap_err();
    place.world.provider.not_listed.store(1, Ordering::SeqCst);
    manager.delete_host(&place.settings, &host.id).await.unwrap();
    assert!(
        manager.hosts.views().is_empty()
            && place.world.provider.destroyed.lock().unwrap().is_empty()
    );

    assert!(manager.hosts.take_scan(now()) && manager.hosts.take_scan(now()), "for some time");
    manager.scan_hosts(&place.settings.load_compute_providers().unwrap()).await;
    let shown: Vec<_> = manager.hosts.views().into_iter().map(|h| (h.id, h.unrecorded)).collect();
    assert_eq!(shown, [(host.id, true)]);
    CLOCK.fetch_add(16 * MINUTE, Ordering::SeqCst);
    assert!(!manager.hosts.take_scan(now()));
}

// CLH-FR-EHCZ: the SSH host of a cloud host is not in the list of the providers.
#[tokio::test]
async fn a_cloud_host_is_in_no_list_of_hosts() {
    use tauri::Manager as _;
    let place = place(ProviderKind::Hetzner);
    place.made().await;
    assert_eq!(place.settings.load_compute_providers().unwrap().len(), 2);
    let app = tauri::test::mock_app();
    app.manage(place.settings);
    app.manage(ComputeState::with(std::sync::Arc::new(place.world.manager)));
    let listed = list_compute_providers(app.handle().clone(), app.state()).await.unwrap();
    let ids: Vec<&str> = listed.iter().map(|provider| provider.record.id.as_str()).collect();
    assert_eq!(ids, ["cp-1"]);
}

// CLH-FR-QMTU: a VM with no project is announced, but not while the author can still
// be at the first move.
#[tokio::test]
async fn a_vm_with_no_project_is_announced() {
    let place = place(ProviderKind::Hetzner);
    let manager = &place.world.manager;
    let host = place.made().await;
    let environment = host.environment.clone().unwrap();
    let shown = |minutes: u64| manager.hosts.unused(host.created_at_ms + minutes * MINUTE).len();
    assert_eq!((shown(29), shown(30)), (0, 1));
    manager.hosts.note_power(&host.id, Some(Power::Stopped), 0);
    assert_eq!(shown(30), 0, "the author stopped it");
    manager.hosts.note_power(&host.id, Some(Power::Running), 0);
    manager.hosts.note_use("another");
    assert_eq!(shown(30), 1);
    CLOCK.fetch_add(48 * 60 * MINUTE, Ordering::SeqCst);
    let told = notices(manager, &[]);
    assert_eq!((told[0].kind, told[0].hourly), (NoticeKind::HostUnused, Some(host.offer.hourly)));
    manager.hosts.note_use(&environment);
    assert_eq!(notices(manager, &[]), []);
}

// CLH-FR-ZLJS: the application ended during a change of the size, and the VM says
// which size it has.
#[tokio::test]
async fn a_size_that_broke_off_is_read_from_the_vm() {
    use ProviderKind::{Aws, Hetzner};
    for (kind, next, has, resized, held) in [
        (Hetzner, 1, "cx43", false, ("cx43", 80)),
        (Hetzner, 1, "cx33", false, ("cx33", 80)),
        // The type changes before the disk.
        (Aws, 1, "cx43", false, ("cx43", 80)),
        (Aws, 1, "cx43", true, ("cx43", 100)),
        (Aws, 1, "cx33", true, ("cx33", 100)),
        // Only the disk becomes larger.
        (Aws, 0, "cx33", false, ("cx33", 80)),
        (Aws, 0, "cx33", true, ("cx33", 100)),
    ] {
        let place = place(kind);
        let manager = &place.world.manager;
        let host = place.made().await;
        let next = place.offers(if kind == Aws { 100 } else { 1 }).await.remove(next);
        manager
            .hosts
            .update(&host.id, |host| (host.resizing, host.resized) = (Some(next), resized))
            .unwrap();
        place.world.provider.machines.lock().unwrap()[0].server_type = Some(has.to_string());
        CLOCK.fetch_add(MINUTE, Ordering::SeqCst);
        manager.look_at_hosts(&place.settings).await;
        let now = manager.hosts.get(&host.id).unwrap();
        let size = (&*now.offer.server_type, now.offer.disk_gb);
        assert_eq!((size, now.resizing), (held, None), "{kind:?} {has} {resized}");
    }
}
