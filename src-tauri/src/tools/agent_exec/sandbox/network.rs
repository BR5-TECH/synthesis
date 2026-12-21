//! EAC-FR-CGCE / EAC-FR-DMYB / EAC-FR-BZPC: the egress rules of one VM, as the
//! microsandbox network policy states them. Compiled for Linux and macOS, under test as
//! well, so the rules are asserted without a VM.

use microsandbox::{NetworkAction, NetworkPolicy};
use microsandbox_network::builder::NetworkBuilder;

use super::SandboxSpec;
use crate::isolation::AllowedHost;

/// EAC-FR-CGCE: the network settings of one VM. DNS rebind protection is off
/// in both switch positions: it answers NXDOMAIN for a private address before
/// any egress rule runs, also for an allowed name, and the egress rules alone
/// hold the block.
pub(super) fn configure(network: NetworkBuilder, policy: NetworkPolicy) -> NetworkBuilder {
    network.policy(policy).dns(|dns| dns.rebind_protection(false))
}

/// EAC-FR-CGCE / EAC-FR-DMYB / EAC-FR-BZPC: the egress rules of one VM.
pub(super) fn policy(spec: &SandboxSpec) -> Result<NetworkPolicy, String> {
    if !spec.network.block_local_network {
        return Ok(NetworkPolicy::allow_all());
    }
    let allowed = spec.network.allowed.clone();
    let gateway = spec.network.gateway_addresses.clone();
    let served_port = spec.network.served_port;
    NetworkPolicy::builder()
        .default_egress(NetworkAction::Deny)
        .default_ingress(NetworkAction::Allow)
        // DNS through the sandbox gateway stays allowed.
        .egress(|r| r.udp().tcp().port(53).allow_host())
        // EAC-FR-RIUD: the agent MCP endpoint of this machine, one TCP port.
        .egress(move |r| {
            if let Some(port) = served_port {
                r.tcp().port(port).allow_host();
            }
            r
        })
        .egress(move |r| {
            for host in &allowed {
                match host {
                    AllowedHost::Network(cidr) => {
                        r.allow().cidr(cidr.clone());
                    }
                    AllowedHost::HostName(name) => {
                        r.allow().domain(name.clone());
                    }
                    AllowedHost::HostMachine => {
                        r.allow_host();
                    }
                }
            }
            // EAC-FR-BZPC: each gateway address that is not public.
            for address in &gateway {
                let prefix = if address.is_ipv4() { 32 } else { 128 };
                r.allow().cidr(format!("{address}/{prefix}"));
            }
            r
        })
        // Outbound internet access is always allowed.
        .egress(|r| r.allow_public())
        .build()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::{SandboxMount, SandboxNetwork};
    use super::*;

    fn spec(block: bool, allowed: Vec<AllowedHost>) -> SandboxSpec {
        SandboxSpec {
            image: "agent:1".into(),
            owner: "1000:1000".into(),
            cpus: 1,
            memory_gib: 1,
            disk_gib: 8,
            mounts: Vec::<SandboxMount>::new(),
            network: SandboxNetwork {
                block_local_network: block,
                allowed,
                gateway_addresses: Vec::new(),
                served_port: None,
            },
            docker_daemon: false,
        }
    }

    fn rules(policy: &NetworkPolicy) -> Vec<serde_json::Value> {
        let json = serde_json::to_value(policy).unwrap();
        json["rules"].as_array().cloned().unwrap_or_default()
    }

    // EAC-FR-CGCE: with the switch on, egress is denied by default, DNS through
    // the gateway comes first, and the public internet is allowed last.
    #[test]
    fn the_block_switch_denies_by_default_and_allows_dns_and_the_internet() {
        let policy = policy(&spec(true, Vec::new())).unwrap();
        let json = serde_json::to_value(&policy).unwrap();
        assert_eq!(json["default_egress"], "deny");
        let rules = rules(&policy);
        assert_eq!(rules.len(), 2, "{rules:?}");
        assert_eq!(rules[0]["destination"]["group"], "host");
        assert_eq!(rules[0]["ports"][0]["start"], 53);
        assert_eq!(rules[1]["destination"]["group"], "public");
        assert_eq!(rules[1]["action"], "allow");
    }

    // EAC-FR-RIUD, EAC-FR-CGCE: with the block switch on, the port of the
    // agent MCP endpoint is allowed on this machine, after DNS and before the
    // public rule. With the switch off, nothing is denied.
    #[test]
    fn the_endpoint_port_is_allowed_on_this_machine() {
        let mut blocked = spec(true, Vec::new());
        blocked.network.served_port = Some(40123);
        let stated = rules(&policy(&blocked).unwrap());
        assert_eq!(stated.len(), 3, "{stated:?}");
        assert_eq!(stated[1]["destination"]["group"], "host");
        assert_eq!(stated[1]["ports"][0]["start"], 40123);
        assert_eq!(stated[1]["action"], "allow");
        let mut open = spec(false, Vec::new());
        open.network.served_port = Some(40123);
        let allowed = policy(&open).unwrap();
        assert_eq!(serde_json::to_value(&allowed).unwrap()["default_egress"], "allow");
    }

    // EAC-FR-DMYB: each allowed host becomes an allow rule before the public
    // rule: a range, a name, and this machine through the gateway.
    #[test]
    fn allowed_hosts_become_allow_rules() {
        let policy = policy(&spec(
            true,
            vec![
                AllowedHost::Network("10.1.0.0/16".into()),
                AllowedHost::HostName("gateway.lan".into()),
                AllowedHost::HostMachine,
            ],
        ))
        .unwrap();
        let rules = rules(&policy);
        assert_eq!(rules.len(), 5, "{rules:?}");
        let text = serde_json::to_string(&rules[1..4]).unwrap();
        assert!(text.contains("10.1.0.0/16"), "{text}");
        assert!(text.contains("gateway.lan"), "{text}");
        assert_eq!(rules[3]["destination"]["group"], "host");
        assert!(rules[1..4].iter().all(|r| r["action"] == "allow"));
        assert_eq!(rules[4]["destination"]["group"], "public");
    }

    // EAC-FR-CGCE: with the switch off, no egress is denied.
    #[test]
    fn the_switch_off_denies_no_egress() {
        let policy = policy(&spec(false, vec![AllowedHost::HostMachine])).unwrap();
        let json = serde_json::to_value(&policy).unwrap();
        assert_eq!(json["default_egress"], "allow");
        assert!(rules(&policy).is_empty());
    }

    // EAC-FR-BZPC: each gateway address is an allow rule before the public
    // rule, and none is stated with the switch off.
    #[test]
    fn gateway_addresses_become_allow_rules_before_the_public_rule() {
        let mut with_gateway = spec(true, Vec::new());
        with_gateway.network.gateway_addresses =
            vec!["10.20.30.40".parse().unwrap(), "fd00::7".parse().unwrap()];
        let stated = rules(&policy(&with_gateway).unwrap());
        assert_eq!(stated.len(), 4, "{stated:?}");
        let text = serde_json::to_string(&stated[1..3]).unwrap();
        assert!(text.contains("10.20.30.40/32"), "{text}");
        assert!(text.contains("fd00::7/128"), "{text}");
        assert!(stated[1..3].iter().all(|r| r["action"] == "allow"));
        assert_eq!(stated[3]["destination"]["group"], "public");

        with_gateway.network.block_local_network = false;
        assert!(rules(&policy(&with_gateway).unwrap()).is_empty());
    }

    // EAC-FR-CGCE: DNS rebind protection is off, so a name that resolves to a
    // private address resolves, and the egress rules hold the block.
    #[test]
    fn dns_rebind_protection_is_off() {
        for block in [true, false] {
            let network =
                configure(NetworkBuilder::new(), policy(&spec(block, Vec::new())).unwrap())
                    .build()
                    .expect("the network builds");
            assert!(!network.dns.rebind_protection, "block switch {block}");
        }
    }
}
