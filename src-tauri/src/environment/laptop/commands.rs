//! The commands of the laptop for its environments (`RNC-remote-connection.md`,
//! "Contract surface").

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{Emitter, Manager, State};

use super::install::{self, Step, Wish};
use super::keep::{this_laptop, State as LinkState};
use super::reach::{self, Failure};
use super::record::{self, DirectAddress, EnvironmentRecord, Way};
use super::{address, keys, Environments, View, ENVIRONMENT_CHANGED};
use crate::compute::commands::{back_in_use, manager, save_provider};
use crate::compute::config_hosts::save_config_host;
use crate::compute::host_keys;
use crate::compute::registry::{is_cloud_host, ProviderInput, ProviderKind, ProviderRecord};
use crate::compute::ssh_config::{self, ConfigHost};
use crate::environment::copy::{self, Group, Left};
use crate::environment::link::greet;
use crate::environment::pairing::Code;
use crate::environment::protocol::ComesBack;
use crate::global_settings::GlobalSettingsStore;
use crate::runtime::AppHandle;

type All<'a> = State<'a, Arc<Environments>>;

fn failed(message: impl Into<String>) -> Failure {
    Failure::new("environment_failed", message, true)
}

#[tauri::command]
pub async fn list_environments(all: All<'_>) -> Result<Vec<View>, String> {
    Ok(all.records().into_iter().map(|record| all.view(record)).collect())
}

/// How to reach an environment.
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConnectInput {
    /// An environment that has a record.
    pub environment: Option<String>,
    /// A saved SSH host.
    pub ssh_host: Option<String>,
    /// An SSH host to save before the first try: a new one, or one whose sign-in
    /// the author corrected, which can be a jump host.
    pub new_host: Option<ProviderInput>,
    /// RNC-FR-ZQTB: the alias of a host of the SSH configuration file.
    pub config_host: Option<String>,
    /// CPV-FR-HKEY: the fingerprint that the author confirmed.
    pub confirmed_key: Option<String>,
    /// RNC-FR-VOKH: the SSH host of that key. `None` for the host itself.
    pub confirmed_host: Option<String>,
    /// RNC-FR-UPDT: do not wait for the work of an older service.
    pub update_now: bool,
}

/// The answer of a try. A failure is a part of it, because the surface asks the
/// author about some of them, and because a new host is saved also where the try
/// fails.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectAnswer {
    pub environment: Option<View>,
    pub ssh_host: Option<String>,
    pub failure: Option<Failure>,
}

/// RNC-FR-RECO, RNC-FR-SSHX: connect to a known environment, or to the one of an
/// SSH host.
#[tauri::command]
pub async fn connect_environment(
    input: ConnectInput,
    all: All<'_>,
) -> Result<ConnectAnswer, String> {
    let all = all.inner().clone();
    let saved = match input.new_host {
        Some(host) => Some(save_host(&all, host).await.map_err(|failure| failure.message)?.id),
        None => None,
    };
    if let Some(id) = &input.environment {
        if let Some(key) = &input.confirmed_key {
            let own = || all.record(id).ok().and_then(|record| record.ssh_host);
            let host = input.confirmed_host.clone().or_else(own);
            if let Some(host) = host {
                confirm(&all, &host, key).map_err(|failure| failure.message)?;
            }
        }
        if input.update_now {
            all.record(id).map_err(|failure| failure.message)?;
            all.environment(id).update_now(&all);
        }
        let failure = all.connect(id).await.err();
        let environment = all.record(id).ok().map(|record| all.view(record));
        return Ok(ConnectAnswer { environment, ssh_host: None, failure });
    }
    let host = match (input.ssh_host.or(saved), input.config_host) {
        (Some(host), _) => host,
        (None, Some(alias)) => {
            save_named(&all, &alias).await.map_err(|failure| failure.message)?.id
        }
        (None, None) => return Err("Choose an SSH host.".to_string()),
    };
    if let Some(key) = &input.confirmed_key {
        let of = input.confirmed_host.as_ref().unwrap_or(&host);
        confirm(&all, of, key).map_err(|failure| failure.message)?;
    }
    let tried = tokio::select! {
        tried = first_connection(&all, &host, input.update_now) => tried,
        () = all.cancelled() => Err(Failure::new("cancelled", "The connection was cancelled.", true)),
    };
    let id = match tried {
        Ok(id) => id,
        Err(failure) => {
            all.log("a host could not be reached", "", None, &failure.code);
            return Ok(ConnectAnswer {
                ssh_host: Some(host),
                failure: Some(failure),
                environment: None,
            });
        }
    };
    corrected(&all, &host);
    let failure = all.connect(&id).await.err();
    let environment = all.record(&id).ok().map(|record| all.view(record));
    Ok(ConnectAnswer { environment, ssh_host: Some(host), failure })
}

async fn save_host(all: &Environments, input: ProviderInput) -> Result<ProviderRecord, Failure> {
    let app = all.app();
    let manager = manager(&app).ok_or_else(|| failed("The SSH hosts cannot be read."))?;
    let input = ProviderInput { kind: ProviderKind::Ssh, ..input };
    let record = save_provider(&manager, &app.state::<GlobalSettingsStore>(), input, None).await?;
    let _ = app.emit(crate::compute::commands::CHANGED_EVENT, ());
    Ok(record)
}

/// EXP-FR-OVDN: the author reached this host, which can be an executor too.
pub(super) fn corrected(all: &Environments, host: &str) {
    let app = all.app();
    if let Some(manager) = manager(&app) {
        back_in_use(&app, &manager, host);
    }
}

/// RNC-FR-ZQTB.
async fn save_named(all: &Environments, alias: &str) -> Result<ProviderRecord, Failure> {
    let app = all.app();
    let manager = manager(&app).ok_or_else(|| failed("The SSH hosts cannot be read."))?;
    let (settings, hosts) = (app.state::<GlobalSettingsStore>(), ssh_config::read());
    let record = save_config_host(&manager, &settings, &hosts, alias).await?;
    let _ = app.emit(crate::compute::commands::CHANGED_EVENT, ());
    Ok(record)
}

fn confirm(all: &Environments, host: &str, fingerprint: &str) -> Result<(), Failure> {
    let app = all.app();
    let manager = manager(&app).ok_or_else(|| failed("The SSH hosts cannot be read."))?;
    host_keys::confirm(&manager, &app.state::<GlobalSettingsStore>(), host, fingerprint)?;
    Ok(())
}

/// The first connection tells which environment the host has. The connection
/// that stays is the next one.
pub(super) async fn first_connection(
    all: &Arc<Environments>,
    host: &str,
    update_now: bool,
) -> Result<String, Failure> {
    let app = all.app();
    let (_, laptop) = this_laptop()?;
    let tell = |step: Step, approval: Option<&str>| {
        let payload = json!({ "id": null, "sshHost": host, "step": step, "approval": approval });
        let _ = app.emit(ENVIRONMENT_CHANGED, payload);
    };
    let step = |step: Step| tell(step, None);
    let asks = |address: Option<&str>| {
        tell(if address.is_some() { Step::Approve } else { Step::Connect }, address)
    };
    step(Step::Connect);
    let machine = all.open_host(host, &asks, &step).await?;
    let wish = Wish {
        laptop: &laptop,
        comes_back: ComesBack::default(),
        update_now,
        known: false,
        step: &step,
    };
    let opened = install::open(&app, machine, &wish).await?;
    let found = opened.greeted.host.clone();
    opened.greeted.outbox.close();
    let name = manager(&app)
        .and_then(|manager| manager.registry.get(&app.state::<GlobalSettingsStore>(), host).ok())
        .map(|record| record.label)
        .filter(|label| !label.is_empty())
        .unwrap_or(found.name);
    let learned = EnvironmentRecord {
        id: found.environment.clone(),
        name,
        os: found.os,
        ssh_host: Some(host.to_string()),
        ..Default::default()
    };
    note(all, learned)?;
    Ok(found.environment)
}

fn note(all: &Environments, learned: EnvironmentRecord) -> Result<(), Failure> {
    all.app()
        .state::<GlobalSettingsStore>()
        .change_environments(|records| record::note(records, learned))
        .map_err(failed)
}

/// End a connection, or cancel the one that is made for a new environment.
#[tauri::command]
pub async fn disconnect_environment(
    environment: Option<String>,
    all: All<'_>,
) -> Result<(), String> {
    match environment {
        Some(id) => all.disconnect(&id),
        None => all.cancel(),
    }
    Ok(())
}

/// What the author changes of a record.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveInput {
    pub id: String,
    pub name: String,
    pub way: Way,
    pub ssh_host: Option<String>,
    /// RNC-FR-MRVY.
    pub own_addresses: Vec<String>,
}

#[tauri::command]
pub async fn save_environment(environment: SaveInput, all: All<'_>) -> Result<View, String> {
    if environment.name.trim().is_empty() {
        return Err("Enter a name.".to_string());
    }
    all.record(&environment.id).map_err(|failure| failure.message)?;
    let own_addresses = record::own_addresses(environment.own_addresses)?;
    all.change_record(&environment.id, |record| {
        record.name = environment.name.trim().to_string();
        record.way = environment.way;
        // CLH-FR-EHCZ: a cloud host and its environment stay together.
        if !record.ssh_host.as_deref().is_some_and(is_cloud_host) {
            record.ssh_host = environment.ssh_host;
        }
        record.own_addresses = own_addresses;
    });
    all.publish(&environment.id);
    let record = all.record(&environment.id).map_err(|failure| failure.message)?;
    Ok(all.view(record))
}

/// Forget an environment on this laptop. The environment itself stays as it is.
#[tauri::command]
pub async fn remove_environment(environment: String, all: All<'_>) -> Result<(), String> {
    if all.shows(&environment) {
        return Err("Close the windows of this environment first.".to_string());
    }
    let hosted = manager(&all.app()).and_then(|manager| manager.hosts.of_environment(&environment));
    if hosted.is_some() {
        return Err("This environment is on a cloud host. Delete the VM to remove it.".to_string());
    }
    forget(&all, &environment)
}

/// Remove what this laptop keeps of an environment.
pub(super) fn forget(all: &Environments, environment: &str) -> Result<(), String> {
    all.disconnect(environment);
    let app = all.app();
    let store = app.state::<GlobalSettingsStore>();
    store.change_environments(|records| records.retain(|record| record.id != environment))?;
    store.forget_environment_projects(environment)?;
    keys::forget_vault_key(environment);
    all.log("an environment was removed from this laptop", environment, None, "ok");
    let _ = app.emit(ENVIRONMENT_CHANGED, json!({ "id": environment, "removed": true }));
    Ok(())
}

/// RNC-FR-PAIR: become a paired laptop with the code of the host.
#[tauri::command]
pub async fn pair_environment(
    code: String,
    address: Option<String>,
    all: All<'_>,
) -> Result<ConnectAnswer, String> {
    let all = all.inner().clone();
    let own = record::own_addresses(address.into_iter().collect())?;
    if let Some(known) = Code::from_text(&code).and_then(|code| all.record(&code.environment).ok())
    {
        // The pairing adds the address to these.
        record::own_addresses([own.clone(), known.own_addresses].concat())?;
    }
    let answer = |failure| ConnectAnswer { failure: Some(failure), ..Default::default() };
    let Some(code) = Code::from_text(&code) else {
        return Ok(answer(Failure::new(
            "pairing_code_invalid",
            "This is no pairing code. Copy the whole text that the host shows.",
            true,
        )));
    };
    let id = code.environment.clone();
    if let Err(failure) = pair(&all, code, own).await {
        all.log("a pairing did not succeed", &id, Some(reach::Transport::Direct), &failure.code);
        return Ok(answer(failure));
    }
    let failure = all.connect(&id).await.err();
    let environment = all.record(&id).ok().map(|record| all.view(record));
    Ok(ConnectAnswer { environment, ssh_host: None, failure })
}

async fn pair(all: &Environments, code: Code, own: Vec<String>) -> Result<(), Failure> {
    let (identity, laptop) = this_laptop()?;
    let direct = DirectAddress { port: code.port, addresses: code.addresses };
    // The identity is checked before the secret goes out.
    let (reader, writer, _) =
        reach::direct(&direct.with(&own), &code.environment, &identity, false).await?;
    let greeted = greet(reader, writer, &laptop, Some(&code.secret), ComesBack::default()).await?;
    greeted.outbox.close();
    note(
        all,
        EnvironmentRecord {
            id: code.environment,
            name: greeted.host.name,
            os: greeted.host.os,
            direct: Some(direct),
            own_addresses: own,
            ..Default::default()
        },
    )
}

/// RNC-FR-SSHA.
#[tauri::command]
pub async fn list_ssh_config_hosts() -> Result<Vec<ConfigHost>, String> {
    Ok(ssh_config::read())
}

/// The SSH hosts of this laptop, also for a window whose own providers are those
/// of an environment.
#[tauri::command]
pub async fn list_laptop_ssh_hosts(all: All<'_>) -> Result<Vec<ProviderRecord>, String> {
    let store = all.app();
    let records = store.state::<GlobalSettingsStore>().load_compute_providers()?;
    Ok(records
        .into_iter()
        // CLH-FR-EHCZ.
        .filter(|record| record.kind == ProviderKind::Ssh && !is_cloud_host(&record.id))
        .collect())
}

/// RNC-FR-UPDT: do not wait for the work on the host.
#[tauri::command]
pub async fn update_environment_service(
    environment: String,
    all: All<'_>,
) -> Result<ConnectAnswer, String> {
    let all = all.inner().clone();
    all.record(&environment).map_err(|failure| failure.message)?;
    let running = all.environment(&environment);
    running.update_now(&all);
    let failure = running.ready().await.err();
    let environment = all.record(&environment).ok().map(|record| all.view(record));
    Ok(ConnectAnswer { environment, ssh_host: None, failure })
}

/// RNV-FR-COPY. The answer names what did not go along, and what the host cannot
/// use yet.
#[tauri::command]
pub async fn copy_settings_to_environment(
    environment: String,
    groups: Vec<Group>,
    secrets_only: Option<bool>,
    all: All<'_>,
) -> Result<Vec<Left>, String> {
    let (app, id): (AppHandle, _) = (all.app(), environment.clone());
    let to_cloud = is_on_cloud_host(&all.record(&id).map_err(|failure| failure.message)?);
    let packed = tauri::async_runtime::spawn_blocking(move || {
        let store = app.state::<GlobalSettingsStore>();
        let vault = crate::secret_vault::global();
        let digests = digests(&store, &vault, &groups, &id, to_cloud);
        copy::pack(&store, &vault, &groups, to_cloud).map(|packed| (packed, digests))
    });
    let ((mut bundle, mut left), digests) = packed.await.map_err(|error| error.to_string())??;
    if secrets_only == Some(true) {
        bundle.secrets_only = true;
        // What cannot go along was said at the full copy.
        left.clear();
    }
    let bundle: Value = serde_json::to_value(bundle).map_err(|error| error.to_string())?;
    let answer = all
        .environment(&environment)
        .ask("import_environment_settings", json!({ "bundle": bundle }))
        .await?;
    left.extend(serde_json::from_value::<Vec<Left>>(answer).unwrap_or_default());
    all.change_record(&environment, |record| {
        for (group, digest) in digests {
            match digest {
                Some(digest) => record.copied.insert(group, digest),
                None => record.copied.remove(&group),
            };
        }
    });
    all.log("settings were copied to an environment", &environment, None, "ok");
    Ok(left)
}

/// CLH-FR-ZFCF: whether the environment is on a cloud host.
fn is_on_cloud_host(record: &EnvironmentRecord) -> bool {
    record.ssh_host.as_deref().is_some_and(is_cloud_host)
}

type Digests = Vec<(Group, Option<String>)>;

fn digests(
    store: &GlobalSettingsStore,
    vault: &crate::secret_vault::Vault,
    groups: &[Group],
    environment: &str,
    to_cloud: bool,
) -> Digests {
    let of = |group: &Group| {
        let digest = copy::digest(store, vault, *group, environment, to_cloud).ok()?;
        Some((*group, digest))
    };
    groups.iter().filter_map(of).collect()
}

/// RNV-FR-CHNG: the groups whose secrets changed on this laptop after their copy.
#[tauri::command]
pub async fn list_changed_settings(
    environment: String,
    all: All<'_>,
) -> Result<Vec<Group>, String> {
    let record = all.record(&environment).map_err(|failure| failure.message)?;
    let app: AppHandle = all.app();
    let read = tauri::async_runtime::spawn_blocking(move || {
        let groups: Vec<Group> = record.copied.keys().copied().collect();
        let store = app.state::<GlobalSettingsStore>();
        let to_cloud = is_on_cloud_host(&record);
        let now = digests(&store, &crate::secret_vault::global(), &groups, &record.id, to_cloud);
        let changed = |(group, digest): &(Group, Option<String>)| {
            digest.is_some() && record.copied.get(group) != digest.as_ref()
        };
        now.iter().filter(|now| changed(now)).map(|(group, _)| *group).collect()
    });
    read.await.map_err(|error| error.to_string())
}

/// RNC-FR-REOP: the environment projects that had a window at the last quit. The
/// first window of the application asks one time.
#[tauri::command]
pub async fn list_environment_windows(all: All<'_>) -> Result<Vec<String>, String> {
    let addresses = all.app().state::<GlobalSettingsStore>().load_environment_windows()?;
    let known = all.records();
    Ok(addresses
        .into_iter()
        .filter(|text| {
            address::parse(text).is_some_and(|(id, _)| known.iter().any(|record| record.id == id))
        })
        .collect())
}

/// RNC-FR-RETR: the network of the laptop came back, or the author wants a try
/// at once.
#[tauri::command]
pub async fn retry_environment(environment: Option<String>, all: All<'_>) -> Result<(), String> {
    match environment {
        Some(id) => {
            let running = all.environment(&id);
            if running.status().state == LinkState::Connected {
                running.look();
            } else {
                running.want(all.inner());
            }
        }
        None => all.look(None),
    }
    Ok(())
}
