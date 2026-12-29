//! The settings that the author copies from a laptop to an environment
//! (`RNV-remote-environments.md` RNV-FR-COPY).
//!
//! The laptop packs the records and their secrets. The service puts them to its
//! own. No fact of the laptop as a machine goes along: no path of a program, no
//! result of a check, no address that means the laptop itself.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent_protocols::ProtocolBackendRecord;
use crate::agentic::{AgenticRecord, AuthMode};
use crate::agents::default_agent::DefaultAgentRecord;
use crate::agents::Agent;
use crate::ai_api::{AiApiIntegrations, AiApiRecord};
use crate::compute::registry::{
    is_cloud_host, ProviderKind, ProviderRecord, SshAuth, PROVIDER_SECRETS,
};
use crate::github_apps::GithubAppRecord;
use crate::github_tokens::GithubTokenRecord;
use crate::global_settings::GlobalSettingsStore;
use crate::secret_vault::{Mutation, SecretPath, Vault};
use crate::voice_ai::VoiceAiRecord;

/// What the author can choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// The CLI agents and the protocol agents.
    Agents,
    AiProviders,
    Voice,
    Github,
    PersonalAgents,
    Compute,
    Limits,
}

/// What goes through the connection. It holds secrets, so it has no `Debug`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Bundle {
    agentic: Vec<AgenticRecord>,
    active_agentic: Option<String>,
    protocols: Vec<ProtocolBackendRecord>,
    ai_api: Vec<AiApiRecord>,
    active_ai_api: Option<String>,
    voice: Vec<VoiceAiRecord>,
    active_voice: Option<String>,
    github_tokens: Vec<GithubTokenRecord>,
    github_apps: Vec<GithubAppRecord>,
    personal_agents: Vec<Agent>,
    default_agent: Option<DefaultAgentRecord>,
    compute: Vec<ProviderRecord>,
    /// The document, history, and extracted text limits.
    limits: Option<(u8, u8, u32)>,
    secrets: Vec<(SecretPath, String)>,
    /// RNV-FR-CHNG: a record that the host has keeps its settings, and takes the
    /// new secret alone.
    pub secrets_only: bool,
}

/// One thing that did not go along, or that the host cannot use yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Left {
    pub name: String,
    /// `this_computer`, what belongs to it (`key_on_this_computer` and others), or
    /// a code of a check.
    pub reason: String,
}

fn left(name: &str, reason: &str) -> Left {
    Left { name: name.to_string(), reason: reason.to_string() }
}

/// Whether an address means this computer and no other.
fn is_here(address: &str) -> bool {
    url::Url::parse(address).is_ok_and(|url| match url.host() {
        Some(url::Host::Domain(name)) => name == "localhost" || name.ends_with(".localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    })
}

/// RNV-FR-CHNG: a digest of the secrets that a copy of the group takes along, or
/// `None` where it takes none. The environment is a part of it, so two records do
/// not show that they hold the same secret.
pub fn digest(
    store: &GlobalSettingsStore,
    vault: &Vault,
    group: Group,
    environment: &str,
    to_cloud: bool,
) -> Result<Option<String>, String> {
    let (mut bundle, _) = pack(store, vault, &[group], to_cloud)?;
    bundle.secrets.sort();
    let text = serde_json::to_string(&(environment, &bundle.secrets)).map_err(|e| e.to_string())?;
    Ok((!bundle.secrets.is_empty()).then(|| crate::fs::sha256_bytes(text.as_bytes())))
}

/// Pack the chosen groups of this laptop. With `to_cloud`, the environment is on a
/// cloud host, and no credential of a vendor goes there (CLH-FR-ZFCF).
pub fn pack(
    store: &GlobalSettingsStore,
    vault: &Vault,
    groups: &[Group],
    to_cloud: bool,
) -> Result<(Bundle, Vec<Left>), String> {
    let wants = |group| groups.contains(&group);
    let (mut bundle, mut skipped) = (Bundle::default(), Vec::new());
    let mut secrets = |namespace: &[&str], ids: Option<Vec<String>>| {
        let prefix = crate::secret_vault::path(namespace);
        let below = vault.read_below(&prefix).map_err(|error| error.code().to_string())?;
        let is_of = |path: &SecretPath, id: &String| {
            let own = &path[prefix.len()];
            own == id || own.starts_with(&format!("{id}:"))
        };
        bundle.secrets.extend(below.into_iter().filter(|(path, _)| {
            ids.as_ref().is_none_or(|ids| ids.iter().any(|id| is_of(path, id)))
        }));
        Ok::<(), String>(())
    };
    if wants(Group::Agents) {
        secrets(crate::agentic::VAULT_NAMESPACE, None)?;
        secrets(crate::agent_protocols::VAULT_NAMESPACE, None)?;
    }
    let (mut ai, mut voice, mut compute) = Default::default();
    if wants(Group::AiProviders) {
        let (records, active) = store.load_ai_api_registry()?;
        let (here, there): (Vec<_>, Vec<_>) =
            records.into_iter().partition(|r| r.base_url.as_deref().is_some_and(is_here));
        skipped.extend(here.iter().map(|r| left(&r.provider, "this_computer")));
        secrets(crate::ai_api::VAULT_NAMESPACE, Some(ids(&there, |r| &r.provider)))?;
        ai = Some((there, active));
    }
    if wants(Group::Voice) {
        let (records, active) = store.load_voice_ai_registry()?;
        let (here, there): (Vec<_>, Vec<_>) =
            records.into_iter().partition(|r| is_here(&r.base_url));
        skipped.extend(here.iter().map(|r| left(&r.provider, "this_computer")));
        secrets(crate::voice_ai::VAULT_NAMESPACE, Some(ids(&there, |r| &r.provider)))?;
        voice = Some((there, active));
    }
    if wants(Group::Compute) {
        // CLH-FR-ZFCF: only this laptop starts and ends its cloud hosts.
        let mut records = store.load_compute_providers()?;
        records.retain(|record| !is_cloud_host(&record.id));
        // What belongs to this laptop: a key file, the SSH agent, its place in the
        // tailnet, and its programs.
        let of_laptop = |r: &ProviderRecord| match (r.kind.provisions(), r.auth) {
            (true, _) => to_cloud.then_some("not_on_a_cloud_host"),
            _ if r.proxy_command.is_some() => Some("proxy_on_this_computer"),
            (_, SshAuth::StoredKey) => None,
            (_, SshAuth::Tailscale) => Some("tailscale_on_this_computer"),
            (_, SshAuth::KeyFile | SshAuth::Agent | SshAuth::Automatic) => {
                Some("key_on_this_computer")
            }
        };
        let (here, there): (Vec<_>, Vec<_>) =
            records.into_iter().partition(|r| of_laptop(r).is_some());
        skipped.extend(here.iter().filter_map(|r| Some(left(&r.label, of_laptop(r)?))));
        let known = ids(&there, |r| &r.id);
        let (there, no_way): (Vec<_>, Vec<_>) = there
            .into_iter()
            .partition(|r| r.jump_host_id.as_ref().is_none_or(|jump| known.contains(jump)));
        skipped.extend(no_way.iter().map(|r| left(&r.label, "jump_host_not_copied")));
        // A sign-in renews itself, so two computers cannot share one.
        let (signed_in, own): (Vec<_>, Vec<_>) =
            there.iter().partition(|r| r.kind == ProviderKind::Aws);
        skipped.extend(signed_in.iter().map(|r| left(&r.label, "needs_sign_in")));
        let own: Vec<_> = own.into_iter().cloned().collect();
        secrets(PROVIDER_SECRETS, Some(ids(&own, |r| &r.id)))?;
        compute = Some(there);
    }
    if wants(Group::Github) {
        secrets(crate::github_tokens::VAULT_NAMESPACE, None)?;
        secrets(crate::github_apps::VAULT_NAMESPACE, None)?;
        bundle.github_tokens = store.load_github_token_registry()?;
        bundle.github_apps = store.load_github_app_registry()?;
    }
    if wants(Group::Agents) {
        let (records, active) = store.load_agentic_registry()?;
        bundle.agentic = records.into_iter().map(without_machine).collect();
        bundle.active_agentic = active;
        let records = store.load_protocol_registry()?;
        let (here, there): (Vec<_>, Vec<_>) =
            records.into_iter().partition(|r| r.url.as_deref().is_some_and(is_here));
        skipped.extend(here.iter().map(|r| left(&r.name, "this_computer")));
        bundle.protocols = there
            .into_iter()
            .map(|record| ProtocolBackendRecord { verified_at: None, ..record })
            .collect();
    }
    if let Some((records, active)) = ai {
        (bundle.ai_api, bundle.active_ai_api) = (records, active);
    }
    if let Some((records, active)) = voice {
        (bundle.voice, bundle.active_voice) = (records, active);
    }
    bundle.compute = compute.unwrap_or_default();
    if wants(Group::PersonalAgents) {
        bundle.personal_agents = store.load_agent_registry()?;
        // AGR-FR-KILA: each installation has an identity of its own. A record that
        // holds nothing else is no choice of the author.
        let chosen = store.load_default_agent_record()?;
        bundle.default_agent = chosen
            .map(|record| DefaultAgentRecord { identity: String::new(), ..record })
            .filter(|record| *record != DefaultAgentRecord::default());
    }
    if wants(Group::Limits) {
        bundle.limits = Some((
            store.load_document_limit_percent()?,
            store.load_history_limit_percent()?,
            store.load_extracted_text_limit_kb()?,
        ));
    }
    Ok((bundle, skipped))
}

fn ids<T>(records: &[T], id: impl Fn(&T) -> &String) -> Vec<String> {
    records.iter().map(|record| id(record).clone()).collect()
}

fn without_machine(record: AgenticRecord) -> AgenticRecord {
    AgenticRecord {
        binary_path: None,
        path_origin: Default::default(),
        version: None,
        verified_at: None,
        ..record
    }
}

/// Put `new` over the records with the same id, and keep the others.
fn merge<T>(own: Vec<T>, new: Vec<T>, id: impl Fn(&T) -> String) -> Vec<T> {
    merge_with(own, new, id, |own, new| *own = new)
}

/// `take` brings a new record to the one with the same id.
fn merge_with<T>(
    mut own: Vec<T>,
    new: Vec<T>,
    id: impl Fn(&T) -> String,
    take: impl Fn(&mut T, T),
) -> Vec<T> {
    let mut at: HashMap<String, usize> =
        own.iter().enumerate().map(|(at, record)| (id(record), at)).collect();
    for record in new {
        match at.get(&id(&record)) {
            Some(at) => take(&mut own[*at], record),
            None => {
                at.insert(id(&record), own.len());
                own.push(record);
            }
        }
    }
    own
}

/// Put a bundle to the settings of this environment. The secrets go first, so no
/// record stands with no secret.
pub fn unpack(
    store: &GlobalSettingsStore,
    ai: &AiApiIntegrations,
    vault: &Vault,
    bundle: Bundle,
) -> Result<(), String> {
    // AAP-FR-VRPI: held until the keys and records are written, so a refresh of
    // these providers discards its result.
    let _writing = ai.lock_for_replace(&bundle.ai_api)?;
    let hint_alone = bundle.secrets_only;
    let known = [
        crate::agentic::VAULT_NAMESPACE,
        crate::agent_protocols::VAULT_NAMESPACE,
        crate::ai_api::VAULT_NAMESPACE,
        crate::voice_ai::VAULT_NAMESPACE,
        crate::github_tokens::VAULT_NAMESPACE,
        crate::github_apps::VAULT_NAMESPACE,
        PROVIDER_SECRETS,
    ];
    let secrets: Vec<Mutation> = bundle
        .secrets
        .into_iter()
        .filter(|(path, _)| {
            known.iter().any(|namespace| path.starts_with(&crate::secret_vault::path(namespace)))
        })
        .map(|(path, secret)| Mutation::Set { path, secret })
        .collect();
    if !secrets.is_empty() {
        vault.apply_secret_mutations(&secrets).map_err(|error| error.code().to_string())?;
    }
    if !bundle.agentic.is_empty() {
        let (own, active) = store.load_agentic_registry()?;
        let take = |own: &mut AgenticRecord, new: AgenticRecord| match hint_alone {
            true => {
                own.masked_hint = new.masked_hint;
                own.gateway_masked_hint = new.gateway_masked_hint;
            }
            false => *own = new,
        };
        let records = merge_with(own, bundle.agentic, |r| r.vendor.clone(), take);
        store.save_agentic_registry(records, active.or(bundle.active_agentic))?;
    }
    if !bundle.protocols.is_empty() {
        let own = store.load_protocol_registry()?;
        let take = |own: &mut ProtocolBackendRecord, new: ProtocolBackendRecord| match hint_alone {
            true => own.masked_hint = new.masked_hint,
            false => *own = new,
        };
        store.save_protocol_registry(merge_with(own, bundle.protocols, |r| r.id.clone(), take))?;
    }
    if !bundle.ai_api.is_empty() {
        let (own, active) = store.load_ai_api_registry()?;
        let take = |own: &mut AiApiRecord, new: AiApiRecord| match hint_alone {
            true => own.masked_hint = new.masked_hint,
            false => *own = new,
        };
        let records = merge_with(own, bundle.ai_api, |r| r.provider.clone(), take);
        let new = bundle.active_ai_api.filter(|a| records.iter().any(|r| &r.provider == a));
        store.save_ai_api_registry(records, active.or(new))?;
    }
    if !bundle.voice.is_empty() {
        let (own, active) = store.load_voice_ai_registry()?;
        let take = |own: &mut VoiceAiRecord, new: VoiceAiRecord| match hint_alone {
            true => own.masked_hint = new.masked_hint,
            false => *own = new,
        };
        let records = merge_with(own, bundle.voice, |r| r.provider.clone(), take);
        let new = bundle.active_voice.filter(|a| records.iter().any(|r| &r.provider == a));
        store.save_voice_ai_registry(records, active.or(new))?;
    }
    if !bundle.github_tokens.is_empty() {
        let own = store.load_github_token_registry()?;
        store.save_github_token_registry(merge(own, bundle.github_tokens, |r| r.id.clone()))?;
    }
    if !bundle.github_apps.is_empty() {
        let own = store.load_github_app_registry()?;
        store.save_github_app_registry(merge(own, bundle.github_apps, |r| r.id.clone()))?;
    }
    if !bundle.personal_agents.is_empty() {
        let own = store.load_agent_registry()?;
        store.save_agent_registry(merge(own, bundle.personal_agents, |r| r.id.to_string()))?;
    }
    if let Some(record) = bundle.default_agent {
        store.save_default_agent_record(record)?;
    }
    if !bundle.compute.is_empty() {
        let own = store.load_compute_providers()?;
        let take = |own: &mut ProviderRecord, new: ProviderRecord| match hint_alone {
            true => own.masked_hint = new.masked_hint,
            false => *own = new,
        };
        store.save_compute_providers(merge_with(own, bundle.compute, |r| r.id.clone(), take))?;
    }
    if let Some((document, history, text)) = bundle.limits {
        store.save_document_limit_percent(i64::from(document))?;
        store.save_history_limit_percent(i64::from(history))?;
        store.save_extracted_text_limit_kb(i64::from(text))?;
    }
    Ok(())
}

/// The agents that have a record here and do not work yet.
pub fn not_verified(store: &GlobalSettingsStore) -> Vec<String> {
    let (records, _) = store.load_agentic_registry().unwrap_or_default();
    records.into_iter().filter(|r| r.verified_at.is_none()).map(|r| r.vendor).collect()
}

/// What the check of each CLI agent on the host needs. The tokens are stored
/// already, so none is in it.
pub fn checks(store: &GlobalSettingsStore, copied: &[String]) -> Vec<(String, Value)> {
    let (records, _) = store.load_agentic_registry().unwrap_or_default();
    let of = |r: AgenticRecord| {
        let config = if r.auth_mode == AuthMode::CustomGateway {
            json!({
                "authMode": r.auth_mode,
                "gatewayBaseUrl": r.gateway_base_url,
                "gatewayTokenVar": r.gateway_token_var,
            })
        } else if r.vendor == "codex" {
            json!({ "authMode": r.codex_auth_mode })
        } else {
            json!({})
        };
        (r.vendor, config)
    };
    records.into_iter().filter(|r| copied.contains(&r.vendor)).map(of).collect()
}

impl Bundle {
    pub fn vendors(&self) -> Vec<String> {
        ids(&self.agentic, |r| &r.vendor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::registry::cloud_host_ssh_id;
    use crate::secret_vault::path;

    fn empty_vault() -> Vault {
        let vault = Vault::new(Box::new(crate::secret_vault::test_support::FakeKeyring::default()));
        vault.mark_migrated();
        vault
    }

    // AGR-FR-KILA: the choices for the default agent arrive, and each side keeps its
    // identity. An identity alone is no choice, so it replaces nothing.
    #[test]
    fn a_copy_of_the_default_agent_leaves_the_identity_of_each_side() {
        let (laptop, host) = (GlobalSettingsStore::in_memory(), GlobalSettingsStore::in_memory());
        let own = [&laptop, &host].map(|store| {
            let identity = crate::agents::AgentIdentity::random();
            store.save_default_agent_identity(&identity).unwrap();
            Some(identity)
        });
        let titled = |title: &str| DefaultAgentRecord { title: title.into(), ..Default::default() };
        host.save_default_agent_record(titled("Host")).unwrap();
        let copy = || {
            let vault = empty_vault();
            let (bundle, _) = pack(&laptop, &vault, &[Group::PersonalAgents], false).unwrap();
            assert!(bundle.default_agent.iter().all(|record| record.identity.is_empty()));
            unpack(&host, &AiApiIntegrations::default(), &vault, bundle).unwrap();
            host.load_default_agent_record().unwrap().unwrap().title
        };
        assert_eq!(copy(), "Host");
        laptop.save_default_agent_record(titled("Laptop")).unwrap();
        assert_eq!(copy(), "Laptop");
        let kept = [&laptop, &host].map(|store| store.load_default_agent_identity().unwrap());
        assert_eq!(kept, own);
    }

    // RNV-FR-COPY, CLH-FR-ZFCF: the chosen groups arrive with their secrets, what the
    // environment has stays, and nothing of the laptop as a machine goes along.
    #[test]
    fn a_copy_takes_the_choice_and_no_fact_of_the_laptop() {
        let laptop = GlobalSettingsStore::in_memory();
        let vault = empty_vault();
        let set = |namespace: &[&str], id: &str, secret: &str| {
            let mut path = path(namespace);
            path.push(id.to_string());
            Mutation::Set { path, secret: secret.to_string() }
        };
        vault
            .apply_secret_mutations(&[
                set(crate::agentic::VAULT_NAMESPACE, "claude_code", "t-claude"),
                set(PROVIDER_SECRETS, "vm", "t-vendor"),
                set(PROVIDER_SECRETS, &cloud_host_ssh_id("box"), "t-cloud-host"),
                set(crate::ai_api::VAULT_NAMESPACE, "openai", "t-openai"),
                set(crate::ai_api::VAULT_NAMESPACE, "local", "t-local"),
                set(PROVIDER_SECRETS, "h1", "t-host"),
                set(PROVIDER_SECRETS, "h1:passphrase", "t-pass"),
                set(PROVIDER_SECRETS, "h2", "t-other"),
                set(crate::github_tokens::VAULT_NAMESPACE, "g1", "t-github"),
            ])
            .unwrap();
        let claude = AgenticRecord {
            vendor: "claude_code".to_string(),
            binary_path: Some("/opt/homebrew/bin/claude".to_string()),
            version: Some("2".to_string()),
            verified_at: Some("2026".to_string()),
            selected_model: Some("m".to_string()),
            ..Default::default()
        };
        laptop.save_agentic_registry(vec![claude], Some("claude_code".to_string())).unwrap();
        let api = |provider: &str, base: &str| AiApiRecord {
            provider: provider.to_string(),
            base_url: Some(base.to_string()),
            ..Default::default()
        };
        laptop
            .save_ai_api_registry(
                vec![api("openai", "https://a.example"), api("local", "http://localhost:11434")],
                Some("local".to_string()),
            )
            .unwrap();
        let host = |id: &str, auth| ProviderRecord {
            id: id.to_string(),
            label: id.to_string(),
            auth,
            ..Default::default()
        };
        let vm = ProviderRecord { kind: ProviderKind::Hetzner, ..host("vm", SshAuth::StoredKey) };
        laptop
            .save_compute_providers(vec![
                vm,
                host(&cloud_host_ssh_id("box"), SshAuth::StoredKey),
                host("h1", SshAuth::StoredKey),
                host("h2", SshAuth::Agent),
                host("h3", SshAuth::Tailscale),
                ProviderRecord {
                    proxy_command: Some("nc %h %p".to_string()),
                    ..host("h4", SshAuth::StoredKey)
                },
                ProviderRecord {
                    jump_host_id: Some("h2".to_string()),
                    ..host("h5", SshAuth::StoredKey)
                },
            ])
            .unwrap();

        let groups = [Group::Agents, Group::AiProviders, Group::Compute];
        let to_cloud = |to_cloud| {
            let (bundle, skipped) = pack(&laptop, &vault, &[Group::Compute], to_cloud).unwrap();
            let secrets = bundle.secrets.iter().any(|(_, secret)| secret == "t-vendor");
            let there = bundle.compute.iter().any(|record| record.kind.provisions());
            (there, secrets, skipped.contains(&left("vm", "not_on_a_cloud_host")))
        };
        assert_eq!(to_cloud(true), (false, false, true));
        assert_eq!(to_cloud(false), (true, true, false));
        laptop
            .save_compute_providers(
                laptop
                    .load_compute_providers()
                    .unwrap()
                    .into_iter()
                    .filter(|r| r.id != "vm")
                    .collect(),
            )
            .unwrap();
        // The SSH host of a cloud host stays here in each case, and nothing names it.
        let (bundle, skipped) = pack(&laptop, &vault, &groups, false).unwrap();
        assert_eq!(
            skipped,
            [
                left("local", "this_computer"),
                left("h2", "key_on_this_computer"),
                left("h3", "tailscale_on_this_computer"),
                left("h4", "proxy_on_this_computer"),
                left("h5", "jump_host_not_copied"),
            ]
        );

        let environment = GlobalSettingsStore::in_memory();
        let own = api("mistral", "https://m.example");
        environment.save_ai_api_registry(vec![own], Some("mistral".to_string())).unwrap();
        let theirs = empty_vault();
        unpack(&environment, &AiApiIntegrations::default(), &theirs, bundle).unwrap();
        let (agents, active) = environment.load_agentic_registry().unwrap();
        assert_eq!(active.as_deref(), Some("claude_code"));
        assert_eq!((&agents[0].binary_path, &agents[0].verified_at), (&None, &None));
        assert_eq!(agents[0].selected_model.as_deref(), Some("m"));
        let (apis, active) = environment.load_ai_api_registry().unwrap();
        assert_eq!(ids(&apis, |r| &r.provider), ["mistral", "openai"]);
        assert_eq!(active.as_deref(), Some("mistral"), "the choice of the environment stays");
        let mut arrived: Vec<String> =
            theirs.read_below(&[]).unwrap().into_iter().map(|(_, secret)| secret).collect();
        arrived.sort();
        assert_eq!(arrived, ["t-claude", "t-host", "t-openai", "t-pass"]);
    }
}
