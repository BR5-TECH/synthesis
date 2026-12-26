//! The machines that meet a need, with their prices (CLH-FR-FWUP .. CLH-FR-YNAF).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::store::HostRecord;
use super::{stops_when_idle, HostFailure, Need};
use crate::compute::manager::{blocking, ComputeManager};
use crate::compute::provider::{CpuKind, ServerType};
use crate::compute::registry::{ProviderKind, ProviderRecord};
use crate::compute::size::{DiskSize, KindFacts, MachineSize};
use crate::compute::{ComputeError, ERR_PROVIDER_INVALID, ERR_SPEND};

/// The vendors count a month as this number of hours.
const HOURS_OF_A_MONTH: f64 = 730.0;
/// How long a list of types is used.
const LIST_AGE_MS: u64 = 10 * 60_000;
/// Two reads of one price can differ in the last digits.
const SAME_PRICE: f64 = 1e-6;

/// One machine that a provider can make, and its price.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Offer {
    pub server_type: String,
    pub location: String,
    pub cores: u64,
    pub memory_gb: f64,
    pub disk_gb: u32,
    pub architecture: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<CpuKind>,
    /// With the disk and the public address.
    pub hourly: f64,
    pub monthly: f64,
    /// The price while the VM is stopped, where that is less.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped_monthly: Option<f64>,
    pub currency: String,
    /// MSZ-FR-GRME.
    pub extra_cost: bool,
    /// CLH-FR-NVHE.
    pub stops_when_idle: bool,
    /// What the price is for: a digest that names no account.
    pub terms: String,
}

impl Offer {
    /// The size as the adapter of the kind takes it.
    fn size(&self, facts: &KindFacts) -> MachineSize {
        let disk = facts.disk_rules.map(|_| DiskSize { gb: self.disk_gb, ..Default::default() });
        MachineSize { server_type: self.server_type.clone(), disk }
    }

    fn terms_at(&self, provider: &ProviderRecord) -> String {
        let place = (&provider.id, provider.payer(), &self.location);
        let machine = (&self.server_type, self.disk_gb, &self.architecture);
        let price = format!("{:.6} {:.6} {}", self.hourly, self.monthly, self.currency);
        format!("{:x}", Sha256::digest(format!("cloud host {place:?} {machine:?} {price}")))
    }
}

/// CLH-FR-UGFN: the machine that comes nearest to the need.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Nearest {
    #[serde(flatten)]
    pub offer: Offer,
    /// `cpus`, `memory`, `disk`, `area`, `architecture`, and `cpu`.
    pub misses: Vec<&'static str>,
}

/// CLH-FR-FWUP: what one provider answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderOffers {
    pub provider_id: String,
    pub label: String,
    pub offers: Vec<Offer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nearest: Option<Nearest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<HostFailure>,
}

/// The types of a provider in one location, and what 1 GB of disk costs there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PriceList {
    pub types: Vec<ServerType>,
    pub disk_gb_hourly: f64,
}

/// The lists that this process read, with the time of the read.
pub type PriceLists = Mutex<HashMap<String, (u64, Arc<PriceList>)>>;

fn facts_of(kind: ProviderKind) -> Result<KindFacts, ComputeError> {
    kind.facts().ok_or_else(|| {
        ComputeError::new(ERR_PROVIDER_INVALID, "This provider makes no virtual machines.")
    })
}

/// The provider as it makes the cloud host of an offer. The image is always the
/// default one, because an image of the author can be of another architecture or
/// region, or too old for the service.
pub(super) fn provider_for(
    provider: &ProviderRecord,
    offer: &Offer,
) -> Result<ProviderRecord, ComputeError> {
    let facts = facts_of(provider.kind)?;
    let placed = provider.clone().at(&offer.location).with_size(offer.size(&facts));
    Ok(ProviderRecord { image: facts.image.to_string(), ..placed })
}

fn offer_of(
    provider: &ProviderRecord,
    facts: &KindFacts,
    location: &str,
    list: &PriceList,
    kind: &ServerType,
    least_disk: u32,
) -> Option<Offer> {
    let place = kind.locations.iter().find(|place| place.name == location && place.offered)?;
    // CLH-FR-KLHM.
    let disk_gb = match &facts.disk_rules {
        Some(rules) => least_disk.clamp(rules.gb.min, rules.gb.max),
        None => u32::try_from(kind.disk_gb.unwrap_or_default()).unwrap_or(u32::MAX),
    };
    let disk = match &facts.disk_rules {
        Some(_) => list.disk_gb_hourly * f64::from(disk_gb),
        None => 0.0,
    };
    let stops = stops_when_idle(provider.kind);
    let mut offer = Offer {
        server_type: kind.name.clone(),
        location: location.to_string(),
        cores: kind.cores,
        memory_gb: kind.memory_gb,
        disk_gb,
        architecture: kind.architecture.clone(),
        cpu: kind.cpu,
        hourly: place.hourly + disk,
        monthly: place.monthly.unwrap_or(place.hourly * HOURS_OF_A_MONTH) + disk * HOURS_OF_A_MONTH,
        stopped_monthly: stops.then_some(disk * HOURS_OF_A_MONTH),
        currency: kind.currency.clone(),
        extra_cost: kind.extra_cost,
        stops_when_idle: stops,
        terms: String::new(),
    };
    offer.terms = offer.terms_at(provider);
    Some(offer)
}

/// The parts of the need that the machine misses, and how far away it is.
fn misses(need: &Need, offer: &Offer) -> (Vec<&'static str>, f64) {
    let short = |wanted: u32, has: f64| {
        let wanted = f64::from(wanted);
        if has >= wanted {
            0.0
        } else {
            (wanted - has) / wanted
        }
    };
    let other = |differs: bool| if differs { 1.0 } else { 0.0 };
    let architecture = need.architecture.as_ref();
    let parts = [
        ("cpus", short(need.cpus, offer.cores as f64)),
        ("memory", short(need.memory_gb, offer.memory_gb)),
        ("disk", short(need.disk_gb, f64::from(offer.disk_gb))),
        ("architecture", other(architecture.is_some_and(|a| *a != offer.architecture))),
        ("cpu", other(need.cpu.is_some() && need.cpu != offer.cpu)),
    ];
    let missed = parts.iter().filter(|(_, by)| *by > 0.0).map(|(name, _)| *name).collect();
    (missed, parts.iter().map(|(_, by)| by).sum())
}

/// CLH-FR-FWUP, CLH-FR-UGFN: the matches from the lowest price, or the nearest
/// machine. With `elsewhere`, the location is not in the area of the need.
pub fn match_need(
    provider: &ProviderRecord,
    location: &str,
    elsewhere: bool,
    list: &PriceList,
    need: &Need,
) -> (Vec<Offer>, Option<Nearest>) {
    let Some(facts) = provider.kind.facts() else { return (Vec::new(), None) };
    let of = |kind| offer_of(provider, &facts, location, list, kind, need.disk_gb);
    let mut all: Vec<Offer> = list.types.iter().filter_map(of).collect();
    all.sort_by(|a, b| {
        a.hourly.total_cmp(&b.hourly).then_with(|| a.server_type.cmp(&b.server_type))
    });
    let matches = |offer: &&Offer| !elsewhere && misses(need, offer).0.is_empty();
    let offers: Vec<Offer> = all.iter().filter(matches).cloned().collect();
    if !offers.is_empty() {
        return (offers, None);
    }
    // The first one of equal distance has the lowest price.
    let nearest = all.into_iter().map(|offer| (misses(need, &offer), offer));
    let nearest = nearest.min_by(|((_, a), _), ((_, b), _)| a.total_cmp(b));
    let nearest = nearest.map(|((mut missed, _), offer)| {
        if elsewhere {
            missed.insert(0, "area");
        }
        Nearest { offer, misses: missed }
    });
    (offers, nearest)
}

impl ComputeManager {
    /// The price list of a provider in a location, at most 10 minutes old.
    pub(super) async fn price_list(
        &self,
        provider: &ProviderRecord,
        location: &str,
    ) -> Result<Arc<PriceList>, ComputeError> {
        let key = format!(
            "{:?}",
            (&provider.id, provider.payer(), &provider.masked_hint, location, provider.kind)
        );
        let lists = || self.hosts.prices.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let now = (self.now_ms)();
        if let Some((at, list)) = lists().get(&key) {
            if now.saturating_sub(*at) < LIST_AGE_MS {
                return Ok(list.clone());
            }
        }
        let adapter = self.registry.adapter(&provider.clone().at(location))?;
        let list = blocking(move || {
            Ok(PriceList {
                types: adapter.server_types()?,
                disk_gb_hourly: adapter.disk_gb_hourly()?,
            })
        });
        let list = Arc::new(list.await?);
        lists().insert(key, (now, list.clone()));
        Ok(list)
    }

    /// CLH-FR-BFTK: the location of the offers, and whether it is outside the area.
    async fn offers_of(
        &self,
        provider: &ProviderRecord,
        host: Option<&HostRecord>,
        need: &Need,
    ) -> Result<(Vec<Offer>, Option<Nearest>), ComputeError> {
        let facts = facts_of(provider.kind)?;
        let (location, elsewhere) = match host {
            // CLH-FR-ZLJS: a VM does not move.
            Some(host) => (host.offer.location.clone(), false),
            None => match facts.location_in(&need.area, &provider.location) {
                Some(location) => (location, false),
                None => (provider.location.clone(), true),
            },
        };
        let list = self.price_list(provider, &location).await?;
        let (mut offers, nearest) = match_need(provider, &location, elsewhere, &list, need);
        // A larger disk of a type cannot go back, so a VM whose disk is large
        // enough keeps it.
        let kept = host.map(|host| host.offer.disk_gb).filter(|gb| *gb >= need.disk_gb);
        if let (Some(gb), None) = (kept, facts.disk_rules) {
            for offer in &mut offers {
                offer.disk_gb = gb;
                offer.terms = offer.terms_at(provider);
            }
        }
        Ok((offers, nearest))
    }

    /// CLH-FR-FWUP: ask each provider at the same time. With `host`, only its
    /// provider answers, for the location and the architecture of the VM.
    pub async fn host_offers(
        &self,
        providers: &[ProviderRecord],
        need: &Need,
        host: Option<&HostRecord>,
    ) -> Vec<ProviderOffers> {
        let mut need = need.clone();
        if let Some(host) = host {
            need.architecture = Some(host.offer.architecture.clone());
            need.disk_gb = need.disk_gb.max(host.offer.disk_gb);
        }
        let asked = providers.iter().filter(|provider| {
            provider.kind.provisions() && host.is_none_or(|host| host.provider_id == provider.id)
        });
        let answers = asked.map(|provider| {
            let need = &need;
            async move {
                let (offers, nearest, failure) = match self.offers_of(provider, host, need).await {
                    Ok((offers, nearest)) => (offers, nearest, None),
                    Err(error) => (Vec::new(), None, Some(HostFailure::from(&error))),
                };
                self.log_host(provider.kind, "offers", failure.as_ref().map(|f| f.code.as_str()));
                ProviderOffers {
                    provider_id: provider.id.clone(),
                    label: provider.label.clone(),
                    offers,
                    nearest,
                    failure,
                }
            }
        });
        join_all(answers).await
    }

    /// CLH-FR-YNAF: the offer is the one that the application gave, and the vendor
    /// still has that price.
    pub(super) async fn check_price(
        &self,
        provider: &ProviderRecord,
        offer: &Offer,
    ) -> Result<(), ComputeError> {
        let changed = || {
            ComputeError::new(
                ERR_SPEND,
                "The price of this machine changed, or it was not confirmed. Look at the offers again and confirm the new price.",
            )
        };
        if offer.terms != offer.terms_at(provider) {
            return Err(changed());
        }
        let adapter = self.registry.adapter(&provider_for(provider, offer)?)?;
        let quote = blocking(move || adapter.quote()).await?;
        let same = (quote.price.hourly - offer.hourly).abs() <= SAME_PRICE;
        match same && quote.price.currency == offer.currency {
            true => Ok(()),
            false => {
                self.forget_prices();
                Err(changed())
            }
        }
    }

    fn forget_prices(&self) {
        self.hosts.prices.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
    }

    /// The offer of a machine that exists, where the vendor still lists its type.
    pub(super) async fn offer_of_machine(
        &self,
        provider: &ProviderRecord,
        server_type: &str,
        location: &str,
        disk_gb: Option<u32>,
    ) -> Option<Offer> {
        let facts = provider.kind.facts()?;
        let list = self.price_list(provider, location).await.ok()?;
        let mut kind = list.types.iter().find(|kind| kind.name == server_type)?.clone();
        // It costs the same also where no new VM can have it.
        kind.locations.iter_mut().for_each(|place| place.offered = true);
        let disk = disk_gb.or(facts.disk.map(|disk| disk.gb)).unwrap_or_default();
        let mut offer = offer_of(provider, &facts, location, &list, &kind, disk)?;
        // A VM can keep a disk that is smaller than that of its type.
        offer.disk_gb = disk_gb.unwrap_or(offer.disk_gb);
        Some(offer)
    }
}
