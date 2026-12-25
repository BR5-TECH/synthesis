//! The network of the VMs: which one they are in, and the one rule that lets
//! this computer in (AWP-FR-OBZW .. AWP-FR-RZAX).

use std::net::Ipv4Addr;
use std::time::Duration;

use super::api::{filters, pair, Client, Element, Failure, NO_DEFAULT_NETWORK};
use crate::compute::provider::Purpose;
use crate::compute::{ComputeError, ERR_PROVIDER_INVALID, ERR_SSH_UNREACHABLE};
use crate::http::Request;

const TIMEOUT: Duration = Duration::from_secs(10);

/// The network of the subnet, or the default one of the region.
pub fn network(client: &Client, subnet: &str) -> Result<String, ComputeError> {
    let (action, right, params, list) = if subnet.is_empty() {
        let params = filters(&[("is-default", &["true"])]);
        ("DescribeVpcs", "ec2:DescribeVpcs", params, "vpcSet")
    } else {
        let params = vec![pair("SubnetId.1", subnet)];
        ("DescribeSubnets", "ec2:DescribeSubnets", params, "subnetSet")
    };
    let found = client.ec2(action, &params).map_err(|failure| failure.of(right))?;
    let id = found.items(list).map(|item| item.text("vpcId")).find(|id| !id.is_empty());
    id.map(str::to_string)
        .ok_or_else(|| ComputeError::new(ERR_PROVIDER_INVALID, NO_DEFAULT_NETWORK))
}

/// AWP-FR-LEFN: the public address of this computer, as AWS sees it.
fn own_address(client: &Client) -> Result<Ipv4Addr, ComputeError> {
    let failed = || {
        ComputeError::new(
            ERR_SSH_UNREACHABLE,
            "The public address of this computer could not be read from checkip.amazonaws.com, so AWS cannot let it in. Check the network connection.",
        )
    };
    // SSH uses no proxy, so the address behind a proxy is not the right one.
    let answer = Request::get(&client.services.address, TIMEOUT)
        .direct(true)
        .send()
        .map_err(|_| failed())?;
    answer.text().ok().and_then(|text| text.trim().parse().ok()).ok_or_else(failed)
}

/// One permission of a group for one range of addresses.
#[derive(Clone, Debug, PartialEq)]
struct Rule {
    protocol: String,
    from: String,
    to: String,
    /// `IpRanges` or `Ipv6Ranges`, with the name of the range in it.
    family: (&'static str, &'static str),
    range: String,
}

impl Rule {
    fn ssh_from(address: Ipv4Addr) -> Self {
        Self {
            protocol: "tcp".into(),
            from: "22".into(),
            to: "22".into(),
            family: ("IpRanges", "CidrIp"),
            range: format!("{address}/32"),
        }
    }

    fn all_of(group: &Element) -> Vec<Self> {
        let mut rules = Vec::new();
        for permission in group.items("ipPermissions") {
            let families = [
                ("ipRanges", "cidrIp", ("IpRanges", "CidrIp")),
                ("ipv6Ranges", "cidrIpv6", ("Ipv6Ranges", "CidrIpv6")),
            ];
            for (list, name, family) in families {
                rules.extend(permission.items(list).map(|range| Self {
                    protocol: permission.text("ipProtocol").into(),
                    from: permission.text("fromPort").into(),
                    to: permission.text("toPort").into(),
                    family,
                    range: range.text(name).into(),
                }));
            }
        }
        rules
    }

    fn change(&self, client: &Client, action: &str, group: &str) -> Result<(), Failure> {
        let (list, name) = self.family;
        let mut params = vec![
            pair("GroupId", group),
            pair("IpPermissions.1.IpProtocol", &self.protocol),
            pair(&format!("IpPermissions.1.{list}.1.{name}"), &self.range),
        ];
        // A rule for each protocol has no ports.
        for (name, port) in [("FromPort", &self.from), ("ToPort", &self.to)] {
            if !port.is_empty() {
                params.push(pair(&format!("IpPermissions.1.{name}"), port));
            }
        }
        client.ec2(action, &params).map(|_| ())
    }
}

/// AWP-FR-OBZW, AWP-FR-ZUMF.
fn group_name(purpose: Purpose, owner: &str) -> String {
    match purpose {
        Purpose::Run => format!("synthesis-{owner}"),
        Purpose::Host => format!("synthesis-hosts-{owner}"),
    }
}

/// AWP-FR-SKVD: the group lets in this computer alone. Gives whether that is
/// new.
fn let_in(
    client: &Client,
    id: &str,
    rules: &[Rule],
    address: Ipv4Addr,
) -> Result<bool, ComputeError> {
    let wanted = Rule::ssh_from(address);
    let changed = !rules.contains(&wanted);
    if changed {
        match wanted.change(client, "AuthorizeSecurityGroupIngress", id) {
            Err(failure) if !failure.is("InvalidPermission.Duplicate") => {
                return Err(failure.of("ec2:AuthorizeSecurityGroupIngress"))
            }
            _ => {}
        }
    }
    let old: Vec<_> = rules.iter().filter(|rule| **rule != wanted).collect();
    for rule in &old {
        match rule.change(client, "RevokeSecurityGroupIngress", id) {
            Err(failure) if !failure.is("InvalidPermission.NotFound") => {
                return Err(failure.of("ec2:RevokeSecurityGroupIngress"))
            }
            _ => {}
        }
    }
    if changed || !old.is_empty() {
        crate::logging::log_info(
            &crate::logging::Unpublished,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend, crate::logging::Domain::Remote],
            "compute firewall lets in this computer alone",
            crate::log_fields! { "added" => changed, "removed" => old.len() },
        );
    }
    Ok(changed)
}

fn groups(client: &Client, params: &[(&str, &[&str])]) -> Result<Vec<Element>, ComputeError> {
    client
        .ec2_all("DescribeSecurityGroups", &filters(params), "securityGroupInfo")
        .map_err(|failure| failure.of("ec2:DescribeSecurityGroups"))
}

/// The group of this installation in one network, which lets in this computer.
pub fn group_in(
    client: &Client,
    purpose: Purpose,
    owner: &str,
    network: &str,
) -> Result<String, ComputeError> {
    let address = own_address(client)?;
    let name = group_name(purpose, owner);
    let wanted: [(&str, &[&str]); 2] = [("group-name", &[&name]), ("vpc-id", &[network])];
    for last in [false, true] {
        if let Some(group) = groups(client, &wanted)?.first() {
            let id = group.text("groupId");
            let_in(client, id, &Rule::all_of(group), address)?;
            return Ok(id.to_string());
        }
        let made = client.ec2(
            "CreateSecurityGroup",
            &[
                pair("GroupName", &name),
                pair("GroupDescription", "SSH to the VMs of one Synthesis installation"),
                pair("VpcId", network),
            ],
        );
        match made {
            Ok(made) => {
                let id = made.text("groupId").to_string();
                let_in(client, &id, &[], address)?;
                return Ok(id);
            }
            // Another run made it between the two calls.
            Err(failure) if failure.is("InvalidGroup.Duplicate") && !last => {}
            Err(failure) => return Err(failure.of("ec2:CreateSecurityGroup")),
        }
    }
    Err(ComputeError::new(ERR_SSH_UNREACHABLE, "AWS does not list the firewall of the VMs yet."))
}

/// Let this computer in to each group of this installation in the region.
pub fn allow(client: &Client, purpose: Purpose, owner: &str) -> Result<bool, ComputeError> {
    let groups = groups(client, &[("group-name", &[&group_name(purpose, owner)])])?;
    if groups.is_empty() {
        return Ok(false);
    }
    let address = own_address(client)?;
    let mut changed = false;
    for group in &groups {
        changed |= let_in(client, group.text("groupId"), &Rule::all_of(group), address)?;
    }
    Ok(changed)
}
