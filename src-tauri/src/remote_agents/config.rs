//! The addresses in `.synthesis/project.toml` (RMA-FR-KQTD): the
//! `remoteAgents` array of tables. A save keeps every key that this build does
//! not know.

use std::collections::BTreeMap;
use std::sync::Mutex;

use toml::{Table, Value};

use super::conversation::{ConversationSetting, Level};
use super::Approval;
use crate::fs::RootFs;
use crate::project_settings::public_store::{load_public, save_public};

const KEY: &str = "remoteAgents";

/// Orders each read, change, and write of the addresses.
static WRITES: Mutex<()> = Mutex::new(());

/// The settings of one agent (RMA-FR-YBDR).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentSetting {
    pub enabled: bool,
    pub approval: Approval,
}

impl Default for AgentSetting {
    /// A new agent is on and asks first.
    fn default() -> Self {
        Self { enabled: true, approval: Approval::Ask }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub id: String,
    pub url: String,
    pub settings: BTreeMap<String, AgentSetting>,
    /// RAC-FR-XDSM, in file order.
    pub conversations: Vec<ConversationSetting>,
}

impl Address {
    pub fn setting(&self, key: &str) -> AgentSetting {
        self.settings.get(key).copied().unwrap_or_default()
    }
}

fn text<'a>(table: &'a Table, key: &str) -> Option<&'a str> {
    table.get(key).and_then(Value::as_str).filter(|v| !v.is_empty())
}

/// A table with no id or no url is not an address. Its id is also a part of a
/// file name and of a vault path, so it holds no other character.
fn address_of(table: &Table) -> Option<Address> {
    let id = text(table, "id").filter(|id| crate::notes::is_valid_id(id))?;
    let settings = table
        .get("agents")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_table)
        .filter_map(|agent| {
            let key = text(agent, "key")?;
            let enabled = agent.get("enabled").is_none_or(|v| v.as_bool() == Some(true));
            let approval = match text(agent, "approval") {
                Some("auto") => Approval::Auto,
                _ => Approval::Ask,
            };
            Some((key.to_string(), AgentSetting { enabled, approval }))
        })
        .collect();
    let mut conversations: Vec<ConversationSetting> = Vec::new();
    for found in table
        .get(CONVERSATIONS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_table)
        .filter_map(conversation_of)
    {
        if !conversations.iter().any(|c| c.card_key == found.card_key) {
            conversations.push(found);
        }
    }
    let url = text(table, "url")?.to_string();
    Some(Address { id: id.to_string(), url, settings, conversations })
}

const CONVERSATIONS: &str = "conversations";

/// A table with no card or no nickname is no conversation setting.
fn conversation_of(table: &Table) -> Option<ConversationSetting> {
    Some(ConversationSetting {
        card_key: text(table, "card")?.to_string(),
        enabled: table.get("enabled").and_then(Value::as_bool).unwrap_or(false),
        nickname: text(table, "nickname")?.to_string(),
        title: text(table, "title").unwrap_or_default().to_string(),
        level: text(table, "level").and_then(Level::parse).unwrap_or_default(),
    })
}

fn tables(document: &Table) -> Vec<Table> {
    document
        .get(KEY)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_table)
        .cloned()
        .collect()
}

/// The addresses of the project, in file order. An id that repeats keeps the
/// first table.
pub fn load(root: &RootFs) -> Result<Vec<Address>, String> {
    let mut found: Vec<Address> = Vec::new();
    for address in tables(&load_public(root)?).iter().filter_map(address_of) {
        if !found.iter().any(|a| a.id == address.id) {
            found.push(address);
        }
    }
    Ok(found)
}

/// Change the address tables under one lock.
fn change<T>(
    root: &RootFs,
    apply: impl FnOnce(&mut Vec<Table>) -> Result<T, String>,
) -> Result<T, String> {
    let _writes = WRITES.lock().unwrap_or_else(|e| e.into_inner());
    let mut document = load_public(root)?;
    let mut list = tables(&document);
    let out = apply(&mut list)?;
    if list.is_empty() {
        document.remove(KEY);
    } else {
        document.insert(KEY.into(), Value::Array(list.into_iter().map(Value::Table).collect()));
    }
    save_public(root, &document)?;
    Ok(out)
}

fn position(list: &[Table], id: &str) -> Result<usize, String> {
    list.iter()
        .position(|t| text(t, "id") == Some(id))
        .ok_or_else(|| super::ERR_ADDRESS_NOT_FOUND.to_string())
}

fn refuse_duplicate(list: &[Table], url: &str, except: Option<&str>) -> Result<(), String> {
    let taken = list.iter().any(|t| text(t, "url") == Some(url) && text(t, "id") != except);
    if taken {
        return Err(super::ERR_DUPLICATE_URL.to_string());
    }
    Ok(())
}

pub fn add(root: &RootFs, id: &str, url: &str) -> Result<(), String> {
    change(root, |list| {
        refuse_duplicate(list, url, None)?;
        let mut table = Table::new();
        table.insert("id".into(), Value::String(id.into()));
        table.insert("url".into(), Value::String(url.into()));
        list.push(table);
        Ok(())
    })
}

/// RMA-FR-PLXA: a change of the URL keeps the agent settings.
pub fn set_url(root: &RootFs, id: &str, url: &str) -> Result<(), String> {
    change(root, |list| {
        refuse_duplicate(list, url, Some(id))?;
        let at = position(list, id)?;
        list[at].insert("url".into(), Value::String(url.into()));
        Ok(())
    })
}

pub fn remove(root: &RootFs, id: &str) -> Result<(), String> {
    change(root, |list| {
        let at = position(list, id)?;
        list.remove(at);
        Ok(())
    })
}

/// Store the setting of one agent. A default setting is not written.
pub fn set_setting(
    root: &RootFs,
    id: &str,
    key: &str,
    setting: AgentSetting,
) -> Result<(), String> {
    change(root, |list| {
        let at = position(list, id)?;
        let mut agents: Vec<Value> =
            list[at].get("agents").and_then(Value::as_array).cloned().unwrap_or_default();
        agents.retain(|a| a.as_table().and_then(|t| text(t, "key")) != Some(key));
        if setting != AgentSetting::default() {
            let mut agent = Table::new();
            agent.insert("key".into(), Value::String(key.into()));
            agent.insert("enabled".into(), Value::Boolean(setting.enabled));
            let approval = match setting.approval {
                Approval::Ask => "ask",
                Approval::Auto => "auto",
            };
            agent.insert("approval".into(), Value::String(approval.into()));
            agents.push(Value::Table(agent));
        }
        if agents.is_empty() {
            list[at].remove("agents");
        } else {
            list[at].insert("agents".into(), Value::Array(agents));
        }
        Ok(())
    })
}

/// Store the conversation setting of one card (RAC-FR-XDSM). A save keeps every
/// key of the table that this build does not know.
pub fn set_conversation(
    root: &RootFs,
    id: &str,
    setting: &ConversationSetting,
) -> Result<(), String> {
    change(root, |list| {
        let at = position(list, id)?;
        let mut found: Vec<Value> =
            list[at].get(CONVERSATIONS).and_then(Value::as_array).cloned().unwrap_or_default();
        let same = |v: &Value| {
            v.as_table().and_then(|t| text(t, "card")) == Some(setting.card_key.as_str())
        };
        let place = found.iter().position(same);
        let mut table = place.and_then(|i| found[i].as_table().cloned()).unwrap_or_else(Table::new);
        table.insert("card".into(), Value::String(setting.card_key.clone()));
        table.insert("enabled".into(), Value::Boolean(setting.enabled));
        table.insert("nickname".into(), Value::String(setting.nickname.clone()));
        table.insert("title".into(), Value::String(setting.title.clone()));
        table.insert("level".into(), Value::String(setting.level.code().into()));
        match place {
            Some(i) => found[i] = Value::Table(table),
            None => found.push(Value::Table(table)),
        }
        list[at].insert(CONVERSATIONS.into(), Value::Array(found));
        Ok(())
    })
}
