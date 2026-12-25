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

/// A name or an IP address, and a port.
pub type Endpoint = (String, u16);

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

    /// Each address to try, with its port: those of the author, and then those of
    /// the service (RNC-FR-MRVY).
    pub fn with(&self, own: &[String]) -> Vec<Endpoint> {
        let own = own
            .iter()
            .filter_map(|text| own_address(text))
            .map(|(host, port)| (host, port.unwrap_or(self.port)));
        let told = self.addresses.iter().map(|address| (address.clone(), self.port));
        let mut all: Vec<Endpoint> = Vec::new();
        for address in own.chain(told) {
            if !all.contains(&address) {
                all.push(address);
            }
        }
        all
    }

    /// What the record holds after the service told its state. A service that has no
    /// address now, such as one that waits for its tailnet, keeps the earlier ones
    /// (RNC-FR-HCXM).
    pub fn learned(is_open: bool, told: Option<Self>, before: Option<Self>) -> Option<Self> {
        match (is_open, told) {
            (false, _) => None,
            (true, Some(told)) => Some(told.with_those_of(before)),
            (true, None) => before,
        }
    }

    /// The addresses that the service names, and then those that worked before.
    pub fn with_those_of(mut self, before: Option<DirectAddress>) -> Self {
        for address in before.into_iter().flat_map(|before| before.addresses) {
            if !self.addresses.contains(&address) && self.addresses.len() < MOST_ADDRESSES {
                self.addresses.push(address);
            }
        }
        self
    }
}

/// RNC-FR-MRVY: a name or an IP address, with an optional port. An IPv6 address
/// with a port has brackets.
fn own_address(text: &str) -> Option<(String, Option<u16>)> {
    let known = |host: &str| host.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
    let is_v6 = |host: &str| {
        let (ip, scope) = host.split_once('%').unwrap_or((host, "0"));
        ip.parse::<std::net::Ipv6Addr>().is_ok() && !scope.is_empty() && known(scope)
    };
    let port = |text: &str| text.parse::<u16>().ok().filter(|port| *port > 0);
    if text.is_empty() || text.len() > 253 {
        return None;
    }
    if let Some(rest) = text.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = match after {
            "" => None,
            after => Some(port(after.strip_prefix(':')?)?),
        };
        return is_v6(host).then(|| (host.to_string(), port));
    }
    if is_v6(text) {
        return Some((text.to_string(), None));
    }
    let (host, port) = match text.split_once(':') {
        None => (text, None),
        Some((host, after)) => (host, Some(port(after)?)),
    };
    (!host.is_empty() && known(host)).then(|| (host.to_string(), port))
}

/// The own addresses that the author entered, or a sentence that says which one
/// is wrong.
pub fn own_addresses(entered: Vec<String>) -> Result<Vec<String>, String> {
    let mut own: Vec<String> = Vec::new();
    for address in entered.iter().map(|text| text.trim()).filter(|text| !text.is_empty()) {
        if own_address(address).is_none() {
            return Err(format!(
                "\"{address}\" is no address. Enter a name or an IP address, for example box.example.com:7421."
            ));
        }
        if !own.iter().any(|known| known == address) {
            own.push(address.to_string());
        }
    }
    match own.len() {
        0..=MOST_ADDRESSES => Ok(own),
        _ => Err(format!("Enter at most {MOST_ADDRESSES} addresses.")),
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
    /// RNC-FR-MRVY: only the author changes them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub own_addresses: Vec<String>,
    /// RNV-FR-CHNG: the digest of the secrets of each group at its last copy.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub copied: BTreeMap<Group, String>,
}

impl EnvironmentRecord {
    /// The connections to try, in their order.
    pub fn ways(&self) -> (Option<Vec<Endpoint>>, Option<&str>) {
        let direct = self.direct.as_ref().filter(|_| self.way != Way::SshOnly);
        let direct = direct.map(|direct| direct.with(&self.own_addresses));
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
            for address in learned.own_addresses {
                if !record.own_addresses.contains(&address) {
                    record.own_addresses.insert(0, address);
                }
            }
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

    // RNC-FR-WAYS, RNC-FR-HCXM.
    #[test]
    fn a_service_that_waits_for_its_network_keeps_its_addresses() {
        let at = |list: &[&str]| {
            let addresses = list.iter().map(|address| address.to_string()).collect();
            Some(DirectAddress { port: 7421, addresses })
        };
        for (name, is_open, told, before, after) in [
            ("a new address", true, at(&["b"]), at(&["a"]), at(&["b", "a"])),
            ("no address now", true, None, at(&["a"]), at(&["a"])),
            ("turned off", false, at(&["b"]), at(&["a"]), None),
        ] {
            assert_eq!(DirectAddress::learned(is_open, told, before), after, "{name}");
        }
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
        let own_addresses = vec!["vpn.example.com:17421".to_string()];
        let second =
            EnvironmentRecord { ssh_host: None, direct: Some(direct), own_addresses, ..first };
        note(&mut records, second);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].name, "Build box");
        let direct =
            Some(vec![("vpn.example.com".to_string(), 17421), ("192.0.2.7".to_string(), 7421)]);
        for (way, expected) in [
            (Way::Automatic, (direct.clone(), Some("h1"))),
            (Way::SshOnly, (None, Some("h1"))),
            (Way::DirectOnly, (direct, None)),
        ] {
            let record = EnvironmentRecord { way, ..records[0].clone() };
            assert_eq!(record.ways(), expected, "{way:?}");
        }
        // RNC-FR-MRVY: with direct connections off, an own address leads nowhere.
        let off = EnvironmentRecord { direct: None, ..records[0].clone() };
        assert_eq!(off.ways(), (None, Some("h1")));
    }

    // RNC-FR-MRVY.
    #[test]
    fn an_own_address_is_a_host_with_an_optional_port() {
        for (text, expected) in [
            ("box.example.com", Some(("box.example.com", None))),
            ("box.example.com:17421", Some(("box.example.com", Some(17421)))),
            ("100.64.0.1:80", Some(("100.64.0.1", Some(80)))),
            ("fd7a:115c:a1e0::1", Some(("fd7a:115c:a1e0::1", None))),
            ("[fd7a:115c:a1e0::1]:80", Some(("fd7a:115c:a1e0::1", Some(80)))),
            ("fe80::1%en0", Some(("fe80::1%en0", None))),
            ("fe80::1%e n", None),
            ("box:0", None),
            ("box:port", None),
            ("[box]:80", None),
            ("[::1]80", None),
            ("https://box", None),
            ("a b", None),
            (":80", None),
        ] {
            let expected = expected.map(|(host, port)| (host.to_string(), port));
            assert_eq!(own_address(text), expected, "{text}");
        }
        let entered = |list: &[&str]| own_addresses(list.iter().map(|a| a.to_string()).collect());
        assert_eq!(entered(&[" a ", "", "a", "b:1"]), Ok(vec!["a".into(), "b:1".into()]));
        assert!(entered(&["a", "b c"]).unwrap_err().contains("\"b c\""));
        assert!(entered(&["a", "b", "c", "d", "e", "f", "g", "h", "i"]).is_err());
    }
}
