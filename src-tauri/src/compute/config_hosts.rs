//! Save a host of the SSH configuration of the author, with the jump hosts of
//! its way (RNC-FR-ZQTB).

use super::commands::save_provider;
use super::manager::ComputeManager;
use super::registry::{
    is_cloud_host, local_user, ProviderInput, ProviderKind, ProviderRecord, SshAuth,
};
use super::ssh_config::ConfigHost;
use super::{ComputeError, ERR_PROVIDER_INVALID};
use crate::global_settings::GlobalSettingsStore;

/// As many as `ComputeManager::host_target` follows.
const MOST_HOSTS: usize = 5;

fn invalid(message: String) -> ComputeError {
    ComputeError::new(ERR_PROVIDER_INVALID, message)
}

/// `user@host:port`, where the user and the port are optional.
fn literal(text: &str) -> ConfigHost {
    let text = text.strip_prefix("ssh://").unwrap_or(text);
    let (user, place) = text.rsplit_once('@').unwrap_or(("", text));
    let (host, port) = match place.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
        Some((host, port)) => (host, port.trim_start_matches(':')),
        // More than one colon is an IPv6 address with no port.
        None if place.matches(':').count() == 1 => place.split_once(':').unwrap_or((place, "")),
        None => (place, ""),
    };
    ConfigHost {
        alias: host.to_string(),
        host: host.to_string(),
        user: user.to_string(),
        port: port.parse().unwrap_or(22),
        ..Default::default()
    }
}

/// The hosts of the way to `alias`, the first one of the way first.
fn way(hosts: &[ConfigHost], alias: &str) -> Result<Vec<ConfigHost>, ComputeError> {
    let named = |name: &str| hosts.iter().find(|host| host.alias == name).cloned();
    let mut found = vec![named(alias)
        .ok_or_else(|| invalid(format!("{alias} is not in your SSH configuration any more.")))?];
    loop {
        let next = found.last().map(|host| host.jump.clone()).unwrap_or_default();
        let mut parts: Vec<&str> =
            next.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            break;
        }
        let first = parts.remove(0);
        // Of a chain, the last one is next to the host, and the chain says the
        // way to each one but the first.
        for part in parts.into_iter().rev() {
            let host = named(part).unwrap_or_else(|| literal(part));
            found.push(ConfigHost { jump: String::new(), proxy_command: String::new(), ..host });
        }
        found.push(named(first).unwrap_or_else(|| literal(first)));
        if found.len() > MOST_HOSTS {
            return Err(invalid(format!(
                "The way to {alias} goes through too many jump hosts, or in a ring."
            )));
        }
    }
    found.reverse();
    Ok(found)
}

pub async fn save_config_host(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    hosts: &[ConfigHost],
    alias: &str,
) -> Result<ProviderRecord, ComputeError> {
    let mut before: Option<ProviderRecord> = None;
    for host in way(hosts, alias)? {
        let user = if host.user.is_empty() { local_user() } else { host.user.clone() };
        let saved = manager.registry.list(settings)?.into_iter().find(|record| {
            record.kind == ProviderKind::Ssh
                && !is_cloud_host(&record.id)
                && (&record.host, record.port, &record.user) == (&host.host, host.port, &user)
        });
        before = Some(match saved {
            Some(saved) => saved,
            None => {
                let input = ProviderInput {
                    label: host.alias,
                    kind: ProviderKind::Ssh,
                    host: host.host,
                    port: host.port,
                    user,
                    auth: SshAuth::Automatic,
                    key_path: host.key_path,
                    jump_host_id: before.map(|jump| jump.id),
                    proxy_command: Some(host.proxy_command).filter(|text| !text.is_empty()),
                    ..Default::default()
                };
                save_provider(manager, settings, input, None).await?
            }
        });
    }
    before.ok_or_else(|| invalid(format!("{alias} is not in your SSH configuration.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::ssh_config;

    // RNC-FR-ZQTB: the way to a host, as `ssh` goes it.
    #[test]
    fn the_way_to_a_host_names_each_jump_host() {
        let text = "
Host box
  ProxyJump lab
Host lab
  HostName lab.example.com
  ProxyJump me@gate.example.com:2222
Host deep
  ProxyJump gate,lab
Host gate
Host six
  ProxyJump [2001:db8::1]:23
Host ring
  ProxyJump ring
";
        let hosts = ssh_config::hosts(text);
        let names = |alias: &str| {
            way(&hosts, alias).map(|found| {
                let shown = |h: ConfigHost| format!("{}@{}:{}", h.user, h.host, h.port);
                found.into_iter().map(shown).collect::<Vec<_>>().join(" ")
            })
        };
        for (alias, expected) in [
            ("gate", Some("@gate:22")),
            ("box", Some("me@gate.example.com:2222 @lab.example.com:22 @box:22")),
            // The chain counts, and not the way that `lab` has by itself.
            ("deep", Some("@gate:22 @lab.example.com:22 @deep:22")),
            ("six", Some("@2001:db8::1:23 @six:22")),
            ("ring", None),
            ("gone", None),
        ] {
            assert_eq!(names(alias).ok().as_deref(), expected, "{alias}");
        }
    }
}
