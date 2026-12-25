//! Which machines meet a need (CLH-FR-FWUP .. CLH-FR-BFTK).

use std::sync::Arc;

use super::world::{world, World, CLOCK, MINUTE};
use crate::compute::hosts::offers::{match_need, PriceList};
use crate::compute::hosts::{HostRecord, Need, Offer};
use crate::compute::provider::{CpuKind, ServerType, ServerTypeLocation};
use crate::compute::registry::{ProviderKind, ProviderRecord};
use crate::compute::{ERR_LOGIN, ERR_SPEND};

/// A type that costs `hourly` in each location of the tests.
pub(super) fn server_type(name: &str, cores: u64, memory_gb: f64, disk: Option<u64>) -> ServerType {
    let place = |(name, offered): (&str, bool)| ServerTypeLocation {
        name: name.to_string(),
        hourly: cores as f64,
        monthly: disk.map(|_| 100.0 * cores as f64),
        offered,
    };
    ServerType {
        name: name.to_string(),
        architecture: if name.starts_with("arm") { "arm64" } else { "amd64" }.to_string(),
        cores,
        memory_gb,
        disk_gb: disk,
        cpu: name.ends_with("-d").then_some(CpuKind::Dedicated),
        extra_cost: false,
        currency: "EUR".to_string(),
        locations: [("fsn1", true), ("ash", !name.contains("eu")), ("us-east-1", true)]
            .map(place)
            .to_vec(),
    }
}

fn need(cpus: u32, memory_gb: u32, disk_gb: u32) -> Need {
    Need { cpus, memory_gb, disk_gb, area: "europe".to_string(), ..Default::default() }
}

fn provider(kind: ProviderKind, location: &str) -> ProviderRecord {
    ProviderRecord {
        id: format!("cp-{kind:?}"),
        kind,
        location: location.to_string(),
        ..Default::default()
    }
}

// CLH-FR-FWUP, CLH-FR-KLHM, CLH-FR-UGFN, CLH-FR-CRYV: the cheapest match comes
// first. With no match, the nearest machine names what it misses.
#[test]
fn a_need_gives_the_matches_or_the_nearest_machine() {
    use ProviderKind::{Aws, Hetzner};
    let types = |disk: fn(u64) -> Option<u64>| {
        let of = |name, cores: u64, memory| server_type(name, cores, memory, disk(cores));
        vec![
            of("large-d", 16, 32.0),
            of("arm-m", 8, 16.0),
            of("small-eu", 2, 4.0),
            of("middle", 8, 16.0),
        ]
    };
    let arm = |need: Need| Need { architecture: Some("arm64".to_string()), ..need };
    let dedicated = |need: Need| Need { cpu: Some(CpuKind::Dedicated), ..need };
    for (name, kind, place, elsewhere, need, matches, nearest) in [
        (
            "each one",
            Hetzner,
            "fsn1",
            false,
            need(1, 1, 1),
            vec!["small-eu", "arm-m", "middle", "large-d"],
            None,
        ),
        (
            "not in this place",
            Hetzner,
            "ash",
            false,
            need(1, 1, 1),
            vec!["arm-m", "middle", "large-d"],
            None,
        ),
        ("fixed disk", Hetzner, "fsn1", false, need(1, 1, 100), vec!["large-d"], None),
        (
            "own disk",
            Aws,
            "us-east-1",
            false,
            need(1, 1, 5000),
            vec!["small-eu", "arm-m", "middle", "large-d"],
            None,
        ),
        ("architecture", Hetzner, "fsn1", false, arm(need(1, 1, 1)), vec!["arm-m"], None),
        ("processors", Hetzner, "fsn1", false, dedicated(need(1, 1, 1)), vec!["large-d"], None),
        (
            "too much memory",
            Hetzner,
            "fsn1",
            false,
            need(16, 64, 1),
            vec![],
            Some(("large-d", vec!["memory"])),
        ),
        (
            "too much of all",
            Hetzner,
            "fsn1",
            false,
            need(20, 64, 900),
            vec![],
            Some(("large-d", vec!["cpus", "memory", "disk"])),
        ),
        (
            "a large arm",
            Hetzner,
            "fsn1",
            false,
            arm(need(9, 16, 1)),
            vec![],
            Some(("arm-m", vec!["cpus"])),
        ),
        (
            "too large a disk",
            Aws,
            "us-east-1",
            false,
            need(1, 1, 70_000),
            vec![],
            Some(("small-eu", vec!["disk"])),
        ),
        (
            "another area",
            Hetzner,
            "fsn1",
            true,
            need(1, 1, 1),
            vec![],
            Some(("small-eu", vec!["area"])),
        ),
        ("no type", Hetzner, "hel1", false, need(1, 1, 1), vec![], None),
    ] {
        let fixed = kind == Hetzner;
        let list = PriceList {
            types: types(if fixed { |cores| Some(cores * 10) } else { |_| None }),
            disk_gb_hourly: 0.01,
        };
        let (offers, near) = match_need(&provider(kind, place), place, elsewhere, &list, &need);
        let found: Vec<&str> = offers.iter().map(|offer| &*offer.server_type).collect();
        assert_eq!(found, matches, "{name}");
        let near = near.as_ref().map(|near| (&*near.offer.server_type, near.misses.clone()));
        assert_eq!(near, nearest, "{name}");
    }
}

// CLH-FR-FWUP, CLH-FR-NVHE: the price of an hour, of a month, and of a VM that is
// stopped, with the disk of the need where the author sets it.
#[test]
fn an_offer_has_the_whole_price() {
    use ProviderKind::{Aws, Hetzner};
    for (kind, disk, need_gb, expected) in [
        (Hetzner, Some(80), 10, (80, 2.0, 200.0, None, false)),
        (Aws, None, 10, (20, 2.2, 1606.0, Some(146.0), true)),
        (Aws, None, 100, (100, 3.0, 2190.0, Some(730.0), true)),
    ] {
        let list = PriceList { types: vec![server_type("m", 2, 4.0, disk)], disk_gb_hourly: 0.01 };
        let provider = provider(kind, "fsn1");
        let (offers, _) = match_need(&provider, "fsn1", false, &list, &need(1, 1, need_gb));
        let Offer { disk_gb, hourly, monthly, stopped_monthly, stops_when_idle, .. } = offers[0];
        let cents = |price: f64| (price * 100.0).round() / 100.0;
        let price = (disk_gb, cents(hourly), cents(monthly), stopped_monthly.map(cents));
        assert_eq!((price.0, price.1, price.2, price.3, stops_when_idle), expected, "{kind:?}");
    }
}

/// The price of `world`'s provider for a type is 0.012.
pub(super) fn sell(world: &World, names: &[&str]) {
    let types = names.iter().map(|name| {
        let mut kind = server_type(name, 4, 8.0, Some(80));
        kind.locations.iter_mut().for_each(|place| place.hourly = 0.012);
        kind
    });
    *world.provider.types.lock().unwrap() = types.collect();
}

// CLH-FR-UGFN, CLH-FR-BFTK, CLH-FR-ZLJS: a provider that fails stops no other one.
// The offers come from the location of the record, or from the first one of the
// area. A list is read again after 10 minutes. The offers for a host stay at its
// provider and its location, and keep its disk where that is large enough.
#[tokio::test]
async fn each_provider_answers_for_itself() {
    let world = world();
    sell(&world, &["cx33"]);
    let one = |id: &str, location: &str| ProviderRecord {
        id: id.to_string(),
        ..provider(ProviderKind::Hetzner, location)
    };
    let providers = [
        one("a", "fsn1"),
        one("b", "ash"),
        ProviderRecord { id: "s".into(), ..Default::default() },
    ];
    world.provider.fails.lock().unwrap().push(("types", ERR_LOGIN));
    let europe = need(1, 1, 1);
    let first = world.manager.host_offers(&providers, &europe, None).await;
    let codes: Vec<_> = first.iter().map(|p| p.failure.as_ref().map(|f| f.code.clone())).collect();
    assert_eq!(codes.iter().flatten().collect::<Vec<_>>(), [ERR_LOGIN], "{first:?}");
    assert_eq!(first.iter().map(|p| p.offers.len()).sum::<usize>(), 1);
    let again = world.manager.host_offers(&providers, &europe, None).await;
    let places: Vec<_> = again.iter().map(|p| p.offers[0].location.clone()).collect();
    assert_eq!(places, ["fsn1", "fsn1"], "an SSH host is no provider of machines");

    sell(&world, &["cx33", "cx43"]);
    let count = || async {
        world.manager.host_offers(&providers[..1], &europe, None).await[0].offers.len()
    };
    assert_eq!(count().await, 1, "the list is kept");
    CLOCK.fetch_add(11 * MINUTE, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(count().await, 2);

    let offer = Offer {
        location: "ash".into(),
        architecture: "amd64".into(),
        disk_gb: 40,
        ..Default::default()
    };
    let host = HostRecord { provider_id: "b".into(), offer, ..Default::default() };
    let sizes = |need: Need| {
        let (world, providers, host) = (&world, &providers, &host);
        async move {
            let answers = world.manager.host_offers(providers, &need, Some(host)).await;
            assert_eq!(answers.len(), 1);
            let of = |offer: &Offer| (offer.location.clone(), offer.disk_gb);
            of(&answers[0].offers[0])
        }
    };
    assert_eq!(sizes(need(1, 1, 1)).await, ("ash".to_string(), 40));
    assert_eq!(sizes(need(1, 1, 60)).await, ("ash".to_string(), 80));
}

// CLH-FR-YNAF: only the price that the author saw makes a VM, and only one.
#[tokio::test]
async fn another_price_makes_no_vm() {
    let world = Arc::new(world());
    let settings = crate::global_settings::GlobalSettingsStore::in_memory();
    let provider = one_provider();
    settings.save_compute_providers(vec![provider.clone()]).unwrap();
    sell(&world, &["cx33"]);
    let offers = world.manager.host_offers(&[provider], &need(1, 1, 1), None).await;
    let good = offers[0].offers[0].clone();
    let cheaper = Offer { hourly: 0.001, ..good.clone() };
    let larger = Offer { server_type: "cx93".to_string(), ..good.clone() };
    for offer in [cheaper, larger, Offer { terms: String::new(), ..good.clone() }] {
        let begun = world.manager.begin_host(&settings, "cp-1", offer, "Box").await;
        assert_eq!(begun.unwrap_err().code, ERR_SPEND);
    }
    // The vendor changed the price after the author saw it.
    let mut list =
        PriceList { types: world.provider.types.lock().unwrap().clone(), ..Default::default() };
    list.types[0].locations[0].hourly = 0.013;
    let (stale, _) = match_need(&one_provider(), "fsn1", false, &list, &need(1, 1, 1));
    let begun = world.manager.begin_host(&settings, "cp-1", stale[0].clone(), "Box").await;
    assert_eq!(begun.unwrap_err().code, ERR_SPEND);
    assert!(world.manager.hosts.read().hosts.is_empty());
    assert!(world.manager.begin_host(&settings, "cp-1", good, "Box").await.is_ok());
    // It permits no VM of a run.
    let provider = settings.load_compute_providers().unwrap().remove(0);
    assert_eq!(world.manager.may_provision(&provider).unwrap_err().code, ERR_SPEND);
}

pub(super) fn one_provider() -> ProviderRecord {
    ProviderRecord { location: "fsn1".to_string(), confirmed_price: None, ..super::world::record() }
}
