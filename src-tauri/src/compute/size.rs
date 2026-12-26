//! The size of a VM, the same for each vendor
//! (`specifications/core/MSZ-machine-size.md`). A new vendor adds its facts to
//! [`ProviderKind::facts`], and nothing else here changes.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::aws::AwsSettings;
use super::provider::Quote;
use super::registry::{ProviderKind, ProviderRecord};
use super::{aws, hetzner, ComputeError, ERR_PROVIDER_INVALID};

/// MSZ-FR-XJMK.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineSize {
    pub server_type: String,
    /// `None` where the server type fixes the disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<DiskSize>,
}

/// An absent speed is the base speed of the vendor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSize {
    pub gb: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iops: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub throughput_mib: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Limits {
    pub min: u32,
    pub max: u32,
}

impl Limits {
    fn hold(self, value: u32) -> bool {
        (self.min..=self.max).contains(&value)
    }
}

/// MSZ-FR-NRJR: what the author can set of a disk.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskRules {
    pub gb: Limits,
    /// `None` where the vendor has no such setting.
    pub iops: Option<Limits>,
    pub throughput_mib: Option<Limits>,
    pub iops_per_gb: Option<f64>,
    pub throughput_per_iops: Option<f64>,
}

/// MSZ-FR-ZDER: how the author signs in at a vendor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginWay {
    Token,
    Browser,
}

/// MSZ-FR-ZDER: the locations of one area of the world, in the order of use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct AreaFacts {
    pub area: &'static str,
    pub locations: &'static [&'static str],
}

/// MSZ-FR-PPCK: what differs between the vendors that make VMs.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindFacts {
    pub kind: ProviderKind,
    pub server_type: &'static str,
    pub location: &'static str,
    pub image: &'static str,
    /// The default disk.
    pub disk: Option<DiskSize>,
    pub disk_rules: Option<DiskRules>,
    /// AWP-FR-TUVC: what the login needs, by name. Empty where the vendor has no
    /// names.
    pub permissions: &'static [&'static str],
    pub login: LoginWay,
    pub areas: &'static [AreaFacts],
}

impl KindFacts {
    pub fn area_of(&self, location: &str) -> Option<&'static str> {
        self.areas.iter().find(|area| area.locations.contains(&location)).map(|area| area.area)
    }

    /// CLH-FR-BFTK: the location of a machine in `area`. `own` is the one of the
    /// provider. `None` where the vendor is not in the area.
    pub fn location_in(&self, area: &str, own: &str) -> Option<String> {
        let area = self.areas.iter().find(|facts| facts.area == area)?;
        match area.locations.contains(&own) {
            true => Some(own.to_string()),
            false => area.locations.first().map(|first| first.to_string()),
        }
    }
}

/// MSZ-FR-JMUR: a price, and what it is for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SizeQuote {
    #[serde(flatten)]
    pub quote: Quote,
    /// [`ProviderRecord::spend_terms`] at the quote.
    pub terms: String,
}

impl ProviderKind {
    /// The kind after this one. Each kind has a line, so no list can miss one.
    fn after(self) -> Option<Self> {
        match self {
            ProviderKind::Ssh => Some(ProviderKind::Hetzner),
            ProviderKind::Hetzner => Some(ProviderKind::Aws),
            ProviderKind::Aws => None,
        }
    }

    /// `None` for a kind that makes no machines.
    pub fn facts(self) -> Option<KindFacts> {
        match self {
            ProviderKind::Ssh => None,
            ProviderKind::Hetzner => Some(KindFacts {
                kind: self,
                server_type: hetzner::DEFAULT_SERVER_TYPE,
                location: hetzner::DEFAULT_LOCATION,
                image: hetzner::DEFAULT_IMAGE,
                disk: None,
                disk_rules: None,
                permissions: &[],
                login: LoginWay::Token,
                areas: hetzner::AREAS,
            }),
            ProviderKind::Aws => Some(KindFacts {
                kind: self,
                server_type: aws::DEFAULT_TYPE,
                location: aws::DEFAULT_REGION,
                image: aws::DEFAULT_IMAGE,
                disk: Some(aws::DEFAULT_DISK),
                disk_rules: Some(aws::DISK_RULES),
                permissions: &aws::PERMISSIONS,
                login: LoginWay::Browser,
                areas: aws::AREAS,
            }),
        }
    }

    pub fn all_facts() -> Vec<KindFacts> {
        let kinds = std::iter::successors(Some(ProviderKind::Ssh), |kind| kind.after());
        kinds.filter_map(Self::facts).collect()
    }
}

fn invalid(message: impl Into<String>) -> ComputeError {
    ComputeError::new(ERR_PROVIDER_INVALID, message)
}

/// Whether a name of the vendor is safe in a request to it.
pub(super) fn is_plain(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// MSZ-FR-EWCB: the size as a record holds it, with the defaults of the kind.
pub fn checked(kind: ProviderKind, size: &MachineSize) -> Result<MachineSize, ComputeError> {
    let Some(facts) = kind.facts() else {
        return Err(invalid("The machines of this provider have no size to choose."));
    };
    let server_type = match size.server_type.trim() {
        "" => facts.server_type,
        name => name,
    };
    if !is_plain(server_type) {
        return Err(invalid("Use letters, digits, and dashes in the server type."));
    }
    let disk = size.disk.or(facts.disk);
    match (&disk, &facts.disk_rules) {
        (Some(disk), Some(rules)) => check_disk(disk, rules)?,
        (Some(_), None) => return Err(invalid(
            "The server type of this vendor fixes the disk. Choose another type for a larger disk.",
        )),
        (None, _) => {}
    }
    Ok(MachineSize { server_type: server_type.to_string(), disk })
}

fn check_disk(disk: &DiskSize, rules: &DiskRules) -> Result<(), ComputeError> {
    if !rules.gb.hold(disk.gb) {
        let Limits { min, max } = rules.gb;
        return Err(invalid(format!("The disk is from {min} GB to {max} GB.")));
    }
    let speed = |value: Option<u32>, limits: Option<Limits>, unit: &str| match (value, limits) {
        (Some(_), None) => Err(invalid(format!("This vendor has no setting for the {unit}."))),
        (Some(value), Some(limits)) if !limits.hold(value) => {
            Err(invalid(format!("The disk speed is from {} to {} {unit}.", limits.min, limits.max)))
        }
        // The base speed counts as the lowest value.
        (value, limits) => Ok(value.or(limits.map(|l| l.min)).unwrap_or_default()),
    };
    let iops = speed(disk.iops, rules.iops, "IOPS")?;
    let throughput = speed(disk.throughput_mib, rules.throughput_mib, "MiB/s")?;
    if let Some(most) = rules.iops_per_gb.map(|ratio| f64::from(disk.gb) * ratio) {
        if f64::from(iops) > most {
            return Err(invalid(format!("A disk of {} GB has at most {most:.0} IOPS.", disk.gb)));
        }
    }
    if let Some(ratio) = rules.throughput_per_iops {
        if f64::from(throughput) > f64::from(iops) * ratio {
            let needed = (f64::from(throughput) / ratio).ceil();
            return Err(invalid(format!(
                "A throughput of {throughput} MiB/s needs at least {needed:.0} IOPS."
            )));
        }
    }
    Ok(())
}

impl ProviderRecord {
    pub fn size(&self) -> MachineSize {
        MachineSize { server_type: self.server_type.clone(), disk: self.disk }
    }

    /// The same provider with machines of another size, whose price nobody
    /// confirmed yet.
    pub fn with_size(self, size: MachineSize) -> Self {
        Self {
            server_type: size.server_type,
            disk: size.disk,
            architecture: None,
            confirmed_price: None,
            ..self
        }
    }

    /// The same provider with machines in another location. What belongs to the
    /// first location stays behind.
    pub fn at(self, location: &str) -> Self {
        if self.location == location {
            return self;
        }
        let aws = self.aws.map(|aws| AwsSettings { subnet_id: String::new(), ..aws });
        Self { location: location.to_string(), aws, confirmed_price: None, ..self }
    }

    /// Who pays at the vendor, where the record says it.
    pub(super) fn payer(&self) -> String {
        match self.kind {
            // The token decides it, and a new token must reach the held VMs.
            ProviderKind::Ssh | ProviderKind::Hetzner => String::new(),
            ProviderKind::Aws => self
                .aws
                .as_ref()
                .map(|aws| format!("{} {}", aws.account_id, aws.role_name))
                .unwrap_or_default(),
        }
    }

    /// CPV-FR-SPND, MSZ-FR-ELES: a digest of what a confirmed price is for. It
    /// names no account.
    pub fn spend_terms(&self) -> String {
        let limits = (self.idle_timeout_minutes, self.max_lifetime_minutes, self.max_machines);
        let terms = (self.size(), &self.location, self.payer(), limits);
        format!("{:x}", Sha256::digest(format!("{terms:?}")))
    }

    /// The record with its disk in the one place of each vendor. An earlier
    /// version held it in the settings of AWS.
    pub fn settled(mut self) -> Self {
        let earlier = self.aws.as_mut().map(|aws| std::mem::take(&mut aws.disk_gb));
        let earlier = earlier.filter(|gb| *gb > 0).map(|gb| DiskSize { gb, ..Default::default() });
        self.disk = self.disk.or(earlier).or(self.kind.facts().and_then(|facts| facts.disk));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // MSZ-FR-XJMK, MSZ-FR-NRJR, MSZ-FR-EWCB, AWP-FR-WQQT: one check for each
    // vendor, whose sentence names the limit.
    #[test]
    fn a_size_obeys_the_rules_of_its_vendor() {
        use ProviderKind::{Aws, Hetzner, Ssh};
        let disk = |gb, iops, throughput_mib| Some(DiskSize { gb, iops, throughput_mib });
        for (name, kind, server_type, disk, expected) in [
            ("defaults", Aws, " ", None, Ok(("m7i-flex.xlarge", disk(80, None, None)))),
            ("fixed disk", Hetzner, "cx43", None, Ok(("cx43", None))),
            ("smallest", Aws, "a", disk(20, None, None), Ok(("a", disk(20, None, None)))),
            (
                "fastest",
                Aws,
                "a",
                disk(65_536, Some(80_000), Some(2_000)),
                Ok(("a", disk(65_536, Some(80_000), Some(2_000)))),
            ),
            (
                "throughput at the base IOPS",
                Aws,
                "a",
                disk(80, None, Some(750)),
                Ok(("a", disk(80, None, Some(750)))),
            ),
            ("no disk rules", Hetzner, "cx43", disk(80, None, None), Err("fixes the disk")),
            ("no size", Ssh, "a", None, Err("no size")),
            ("name", Aws, "a b", None, Err("letters")),
            ("small disk", Aws, "a", disk(19, None, None), Err("from 20 GB to 65536 GB")),
            ("large disk", Aws, "a", disk(65_537, None, None), Err("from 20 GB")),
            ("few IOPS", Aws, "a", disk(80, Some(2_999), None), Err("3000 to 80000 IOPS")),
            ("many IOPS", Aws, "a", disk(800, Some(80_001), None), Err("80000 IOPS")),
            ("low throughput", Aws, "a", disk(80, None, Some(124)), Err("125 to 2000 MiB/s")),
            ("IOPS for each GB", Aws, "a", disk(20, Some(10_001), None), Err("most 10000 IOPS")),
            ("throughput for each IOPS", Aws, "a", disk(80, None, Some(751)), Err("3004 IOPS")),
        ] {
            let size = MachineSize { server_type: server_type.to_string(), disk };
            match (checked(kind, &size), expected) {
                (Ok(got), Ok((server_type, disk))) => {
                    assert_eq!((&*got.server_type, got.disk), (server_type, disk), "{name}")
                }
                (Err(error), Err(says)) => {
                    assert_eq!(error.code, ERR_PROVIDER_INVALID, "{name}");
                    assert!(error.message.contains(says), "{name}: {error}");
                }
                (got, _) => panic!("{name}: {got:?}"),
            }
        }
    }

    // MSZ-FR-NRJR: a vendor can have a disk size and no speed.
    #[test]
    fn a_vendor_with_no_speed_setting_takes_none() {
        let limits = Limits { min: 10, max: 100 };
        let rules = DiskRules {
            gb: limits,
            iops: None,
            throughput_mib: None,
            iops_per_gb: None,
            throughput_per_iops: None,
        };
        let disk = DiskSize { gb: 50, ..Default::default() };
        assert_eq!(check_disk(&disk, &rules), Ok(()));
        let refused = check_disk(&DiskSize { iops: Some(1), ..disk }, &rules).unwrap_err();
        assert!(refused.message.contains("no setting for the IOPS"), "{refused}");
    }

    // MSZ-FR-PPCK, MSZ-FR-ZDER: the tests of the frontend read the same facts.
    #[test]
    fn the_facts_of_each_vendor_are_the_contract() {
        const CONTRACT: &str = include_str!("../../../src/test/contracts/machineKinds.json");
        let contract: serde_json::Value = serde_json::from_str(CONTRACT).unwrap();
        assert_eq!(serde_json::to_value(ProviderKind::all_facts()).unwrap(), contract);
    }

    // MSZ-FR-ELES, PSS-FR-HGLC: what asks for a new confirmation of the price.
    #[test]
    fn the_terms_of_a_price_are_all_that_it_depends_on() {
        let aws = AwsSettings {
            account_id: "111111111111".to_string(),
            role_name: "Admin".to_string(),
            ..Default::default()
        };
        let record =
            ProviderRecord { kind: ProviderKind::Aws, aws: Some(aws), ..Default::default() };
        let with = |change: fn(&mut ProviderRecord)| {
            let mut changed = record.clone();
            change(&mut changed);
            changed.spend_terms() == record.spend_terms()
        };
        assert!(!record.spend_terms().contains("111111111111"));
        for (name, same, expected) in [
            ("label", with(|r| r.label = "Other".to_string()), true),
            ("type", with(|r| r.server_type = "a".to_string()), false),
            ("disk", with(|r| r.disk = Some(aws::DEFAULT_DISK)), false),
            ("location", with(|r| r.location = "eu-west-1".to_string()), false),
            ("account", with(|r| r.aws.as_mut().unwrap().account_id = "2".to_string()), false),
            ("role", with(|r| r.aws.as_mut().unwrap().role_name = "Dev".to_string()), false),
            ("idle", with(|r| r.idle_timeout_minutes = 1), false),
            ("lifetime", with(|r| r.max_lifetime_minutes = 1), false),
            ("machines", with(|r| r.max_machines = 1), false),
        ] {
            assert_eq!(same, expected, "{name}");
        }
    }
}
