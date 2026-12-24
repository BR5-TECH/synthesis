//! What a laptop keeps of an environment (RNC-FR-RECO, RNC-FR-WAYS).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::environment::copy::Group;

/// RNC-FR-WAYS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// The direct connection first, and then SSH.
    #[default]
    Automatic,
    SshOnly,
    DirectOnly,
}

const MOST_ADDRESSES: usize = 8;

/// Where the service listens on the network.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DirectAddress {
    pub port: u16,
    pub addresses: Vec<String>,
}

impl DirectAddress {
    /// What a service says of itself (RNC-FR-TRST): a few addresses that can be
    /// ones, and a port.
    pub fn told(port: &serde_json::Value, addresses: &serde_json::Value) -> Option<Self> {
        let port = port.as_u64().and_then(|port| u16::try_from(port).ok())?;
        let fits = |text: &&str| {
            let known =
                |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '%' | '_');
            !text.is_empty() && text.len() <= 253 && text.chars().all(known)
        };
        let named = addresses.as_array().into_iter().flatten();
        let addresses: Vec<String> = named
            .filter_map(|address| address.as_str().filter(fits))
            .take(MOST_ADDRESSES)
            .map(str::to_string)
            .collect();
        (port > 0 && !addresses.is_empty()).then_some(Self { port, addresses })
    }

    /// The addresses that the service names, and then those that the author
    /// entered or that worked before.
    pub fn with_those_of(mut self, before: Option<DirectAddress>) -> Self {
        for address in before.into_iter().flat_map(|before| before.addresses) {
            if !self.addresses.contains(&address) && self.addresses.len() < MOST_ADDRESSES {
                self.addresses.push(address);
            }
        }
        self
    }
}

/// One environment. It holds no secret.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EnvironmentRecord {
    /// RNV-FR-IDEN.
    pub id: String,
    pub name: String,
    pub os: String,
    pub way: Way,
    /// The id of an SSH host of the compute providers of this laptop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ssh_host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direct: Option<DirectAddress>,
    /// RNV-FR-CHNG: the digest of the secrets of each group at its last copy.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub copied: BTreeMap<Group, String>,
}

impl EnvironmentRecord {
    /// The connections to try, in their order.
    pub fn ways(&self) -> (Option<&DirectAddress>, Option<&str>) {
        let direct = self.direct.as_ref().filter(|_| self.way != Way::SshOnly);
        let ssh = self.ssh_host.as_deref().filter(|_| self.way != Way::DirectOnly);
        (direct, ssh)
    }
}

/// Add an environment, or bring what a connection learned to its record. The
/// name and the way stay as the author set them.
pub fn note(records: &mut Vec<EnvironmentRecord>, learned: EnvironmentRecord) {
    match records.iter_mut().find(|record| record.id == learned.id) {
        None => records.push(learned),
        Some(record) => {
            record.os = learned.os;
            record.ssh_host = learned.ssh_host.or(record.ssh_host.take());
            record.direct = learned.direct.or(record.direct.take());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-TRST: a host cannot fill the settings of the laptop.
    #[test]
    fn the_addresses_of_a_host_are_few_and_plain() {
        let told = |port: u64, addresses: serde_json::Value| {
            DirectAddress::told(&port.into(), &addresses).map(|told| told.addresses)
        };
        let good = serde_json::json!(["192.0.2.7", "fe80::1%en0", "box.local", "a b", "", 7]);
        let kept = ["192.0.2.7", "fe80::1%en0", "box.local"].map(str::to_string).to_vec();
        assert_eq!(told(7421, good.clone()), Some(kept));
        assert_eq!(told(70_000, good.clone()), None);
        assert_eq!(told(0, good), None);
        assert_eq!(told(1, serde_json::json!("192.0.2.7")), None);
        let many = serde_json::json!(vec!["192.0.2.7"; 1000]);
        assert_eq!(told(1, many).map(|kept| kept.len()), Some(MOST_ADDRESSES));
    }

    // RNC-FR-RECO, RNC-FR-WAYS: a second way to an environment that is known adds
    // to its record, and the way that the author chose decides what is tried.
    #[test]
    fn a_record_gains_a_second_way() {
        let direct = DirectAddress { port: 7421, addresses: vec!["192.0.2.7".to_string()] };
        let mut records = Vec::new();
        let first = EnvironmentRecord {
            id: "ab".to_string(),
            name: "box".to_string(),
            ssh_host: Some("h1".to_string()),
            ..Default::default()
        };
        note(&mut records, first.clone());
        records[0].name = "Build box".to_string();
        let second = EnvironmentRecord { ssh_host: None, direct: Some(direct.clone()), ..first };
        note(&mut records, second);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].name, "Build box");
        for (way, expected) in [
            (Way::Automatic, (Some(&direct), Some("h1"))),
            (Way::SshOnly, (None, Some("h1"))),
            (Way::DirectOnly, (Some(&direct), None)),
        ] {
            let record = EnvironmentRecord { way, ..records[0].clone() };
            assert_eq!(record.ways(), expected, "{way:?}");
        }
    }
}
