//! The conversation settings of a card, the permission levels, and the remote
//! agent that a call by name reaches (`RAC-remote-agent-conversations.md`).

use serde::{Deserialize, Serialize};

use super::config::{self, Address};
use super::operations::{AddressTrust, Cached, Context, NoToken};
use super::{origin_of, AguiInterface, CardConversation, ERR_AGENT_NOT_FOUND, ERR_NO_AGUI};
use crate::fs::RootFs;
use crate::global_settings::AcceptedLevel;

/// The start of the id of each remote agent (RAC-FR-KGGG).
pub const REMOTE_ID_PREFIX: &str = "remote:";

/// RAC-FR-BDWC: what a remote agent can do, the lowest first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    #[default]
    Talk,
    Read,
    Propose,
}

impl Level {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "talk" => Some(Self::Talk),
            "read" => Some(Self::Read),
            "propose" => Some(Self::Propose),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Talk => "talk",
            Self::Read => "read",
            Self::Propose => "propose",
        }
    }
}

/// RAC-FR-BGYX: why a remote agent can not answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unavailable {
    AddressUntrusted,
    UntrustedHost,
    NeedsToken,
    AuthUnsupported,
    NotListed,
    NoAgui,
    AguiVersionUnsupported,
    InvalidAguiUrl,
    CardUnreadable,
    NotRead,
    NicknameTaken,
}

impl Unavailable {
    pub fn code(self) -> &'static str {
        match self {
            Self::AddressUntrusted => "address_untrusted",
            Self::UntrustedHost => "untrusted_host",
            Self::NeedsToken => "needs_token",
            Self::AuthUnsupported => "auth_unsupported",
            Self::NotListed => "not_listed",
            Self::NoAgui => "no_agui",
            Self::AguiVersionUnsupported => "agui_version_unsupported",
            Self::InvalidAguiUrl => "invalid_agui_url",
            Self::CardUnreadable => "card_unreadable",
            Self::NotRead => "not_read",
            Self::NicknameTaken => "nickname_taken",
        }
    }

    /// Whether the card itself can not serve a conversation (RAC-FR-XZIY).
    fn is_of_the_card(self) -> bool {
        matches!(self, Self::NoAgui | Self::AguiVersionUnsupported | Self::InvalidAguiUrl)
    }
}

/// RAC-FR-XDSM: the settings of one card, as the project file holds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversationSetting {
    pub card_key: String,
    pub enabled: bool,
    pub nickname: String,
    pub title: String,
    pub level: Level,
}

/// One card of one address as the settings section sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteConversation {
    pub card_key: String,
    pub card_name: String,
    pub enabled: bool,
    pub nickname: String,
    pub title: String,
    pub level: Level,
    pub effective_level: Level,
    pub agui_version: Option<String>,
    pub origin: Option<String>,
    pub reason: Option<Unavailable>,
}

/// A remote agent that is turned on, as a call by name finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Callee {
    pub agent_id: String,
    pub address_id: String,
    pub card_key: String,
    pub nickname: String,
    pub title: String,
    pub level: Level,
    /// RAC-FR-XZPM.
    pub effective: Level,
    pub interface: Option<AguiInterface>,
    pub reason: Option<Unavailable>,
}

/// The stable id of the agent of a card.
pub fn agent_id_of(address_id: &str, card_key: &str) -> String {
    use sha2::{Digest as _, Sha256};
    let digest = Sha256::digest(card_key.as_bytes());
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("{REMOTE_ID_PREFIX}{address_id}:{hex}")
}

fn level_key(address_id: &str, card_key: &str) -> String {
    format!("{address_id}/{card_key}")
}

/// The nicknames of the remote agents that the project turned on. A file that
/// does not read holds none.
pub fn enabled_nicknames(root: &RootFs) -> Vec<String> {
    config::load(root)
        .unwrap_or_default()
        .into_iter()
        .flat_map(|a| a.conversations)
        .filter(|c| c.enabled)
        .map(|c| c.nickname)
        .collect()
}

/// The part of the card of `key` that serves conversations, with its name.
fn card_of<'a>(cached: &'a Cached, key: &str) -> Option<(&'a str, &'a CardConversation)> {
    cached
        .agents
        .iter()
        .find(|d| d.conversation.card_key == key)
        .map(|d| (d.card_name.as_str(), &d.conversation))
}

/// The card keys of a read, each one time, in list order.
fn card_keys(cached: &Cached) -> Vec<&str> {
    let mut keys: Vec<&str> = Vec::new();
    for draft in &cached.agents {
        let key = draft.conversation.card_key.as_str();
        if !key.is_empty() && !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

/// Why the card of one address can not answer now.
fn reason_of(
    trust: &AddressTrust,
    has_token: bool,
    cached: &Cached,
    card: Option<&CardConversation>,
) -> Option<Unavailable> {
    if !trust.trusted {
        return Some(Unavailable::AddressUntrusted);
    }
    let Some(card) = card else {
        return Some(match cached.read_at {
            Some(_) => Unavailable::NotListed,
            None => Unavailable::NotRead,
        });
    };
    if card.reason.is_some() {
        return card.reason;
    }
    let Some(interface) = &card.interface else { return Some(Unavailable::NoAgui) };
    if !trust.origin(&interface.url) {
        Some(Unavailable::UntrustedHost)
    } else if card.requires_token && !has_token {
        Some(Unavailable::NeedsToken)
    } else {
        None
    }
}

impl Context<'_> {
    /// RAC-FR-XZPM: the lower of the level of the definition and the level that
    /// this computer accepted for the URL of the address.
    fn effective_level(
        &self,
        address: &Address,
        card_key: &str,
        level: Level,
    ) -> Result<Level, String> {
        let accepted = self.settings.load_remote_agent_levels(&self.key)?;
        let accepted = accepted
            .get(&level_key(&address.id, card_key))
            .filter(|record| record.url == address.url)
            .and_then(|record| Level::parse(&record.level))
            .unwrap_or_default();
        Ok(level.min(accepted))
    }

    /// The rows of one address: each card of the last read, then each definition
    /// whose card the read does not hold.
    pub(super) fn conversations_of(
        &self,
        address: &Address,
        trust: &AddressTrust,
        has_token: bool,
        cached: &Cached,
    ) -> Result<Vec<RemoteConversation>, String> {
        let mut keys = card_keys(cached);
        for setting in &address.conversations {
            if !keys.contains(&setting.card_key.as_str()) {
                keys.push(&setting.card_key);
            }
        }
        keys.into_iter()
            .map(|key| {
                let setting = address.conversations.iter().find(|c| c.card_key == key);
                let card = card_of(cached, key);
                let level = setting.map(|s| s.level).unwrap_or_default();
                let interface = card.and_then(|(_, c)| c.interface.as_ref());
                Ok(RemoteConversation {
                    card_key: key.to_string(),
                    card_name: card.map_or(key, |(name, _)| name).to_string(),
                    enabled: setting.is_some_and(|s| s.enabled),
                    nickname: setting.map(|s| s.nickname.clone()).unwrap_or_default(),
                    title: setting.map(|s| s.title.clone()).unwrap_or_default(),
                    level,
                    effective_level: self.effective_level(address, key, level)?,
                    agui_version: interface.map(|i| i.version.clone()),
                    origin: interface.and_then(|i| origin_of(&i.url)),
                    reason: reason_of(trust, has_token, cached, card.map(|(_, c)| c)),
                })
            })
            .collect()
    }

    /// Each remote agent that is turned on, in file order. A nickname that an
    /// earlier one holds is `nickname_taken`.
    pub fn callees(&self) -> Result<Vec<Callee>, String> {
        let mut callees: Vec<Callee> = Vec::new();
        for address in self.addresses()? {
            if !address.conversations.iter().any(|c| c.enabled) {
                continue;
            }
            let trust = self.trust_of(&address)?;
            let has_token = self.token_of(&address).is_some();
            let cached = self.cached(&address);
            for setting in address.conversations.iter().filter(|c| c.enabled) {
                let card = card_of(&cached, &setting.card_key).map(|(_, c)| c);
                let taken =
                    callees.iter().any(|c| c.nickname.eq_ignore_ascii_case(&setting.nickname));
                let reason = match taken {
                    true => Some(Unavailable::NicknameTaken),
                    false => reason_of(&trust, has_token, &cached, card),
                };
                callees.push(Callee {
                    agent_id: agent_id_of(&address.id, &setting.card_key),
                    address_id: address.id.clone(),
                    card_key: setting.card_key.clone(),
                    nickname: setting.nickname.clone(),
                    title: setting.title.clone(),
                    level: setting.level,
                    effective: self.effective_level(&address, &setting.card_key, setting.level)?,
                    interface: card.and_then(|c| c.interface.clone()),
                    reason,
                });
            }
        }
        Ok(callees)
    }

    /// The remote agent of one id, as it stands now.
    pub fn callee(&self, agent_id: &str) -> Result<Option<Callee>, String> {
        Ok(self.callees()?.into_iter().find(|c| c.agent_id == agent_id))
    }

    /// RAC-FR-TNJV: the token for one run, checked before each request.
    pub fn run_token(&self, callee: &Callee, url: &str) -> Result<Option<String>, NoToken> {
        self.token_for(&callee.address_id, url)
    }

    /// RAC-FR-XDSM, RAC-FR-JQZC, RAC-FR-MVLA: store the settings of one card,
    /// and accept its level on this computer. `local` holds the nicknames of the
    /// local agents of the project.
    pub fn set_conversation(
        &self,
        address_id: &str,
        setting: ConversationSetting,
        local: &[String],
    ) -> Result<(), String> {
        let address = self.address(address_id)?;
        let cached = self.cached(&address);
        let card = card_of(&cached, &setting.card_key).map(|(_, c)| c);
        let stored = address.conversations.iter().find(|c| c.card_key == setting.card_key);
        // RAC-FR-MVLA: only a level that the author changes is accepted. A save
        // of another field accepts nothing that came with a pull.
        let changed = setting.level != stored.map(|c| c.level).unwrap_or_default();
        if card.is_none() && stored.is_none() {
            return Err(ERR_AGENT_NOT_FOUND.to_string());
        }
        let title = crate::agents::normalise_title(&setting.title);
        let setting = ConversationSetting { title, ..setting };
        crate::agents::validate_nickname(&setting.nickname)?;
        if setting.enabled {
            if card.is_some_and(|c| c.reason.is_some_and(Unavailable::is_of_the_card)) {
                return Err(ERR_NO_AGUI.to_string());
            }
            self.refuse_taken(address_id, &setting, local)?;
        }
        config::set_conversation(&self.root, address_id, &setting)?;
        if !changed {
            return Ok(());
        }
        let record = AcceptedLevel { url: address.url, level: setting.level.code().to_string() };
        let agent = level_key(address_id, &setting.card_key);
        self.settings.save_remote_agent_level(&self.key, &agent, record)
    }

    fn refuse_taken(
        &self,
        address_id: &str,
        setting: &ConversationSetting,
        local: &[String],
    ) -> Result<(), String> {
        let same = |name: &str| name.eq_ignore_ascii_case(&setting.nickname);
        let remote = self.addresses()?.iter().any(|a| {
            a.conversations.iter().any(|c| {
                let own = a.id == address_id && c.card_key == setting.card_key;
                !own && c.enabled && same(&c.nickname)
            })
        });
        if remote
            || crate::agents::default_agent::is_reserved_name(&setting.nickname)
            || local.iter().any(|n| same(n))
        {
            return Err(crate::agents::ERR_NICKNAME_TAKEN.to_string());
        }
        Ok(())
    }

    /// RAC-FR-MVLA: accept the level that the definition holds now.
    pub fn accept_level(
        &self,
        address_id: &str,
        card_key: &str,
        level: Level,
    ) -> Result<(), String> {
        let address = self.address(address_id)?;
        if !self.trust_of(&address)?.trusted {
            return Err(super::ERR_ADDRESS_UNTRUSTED.to_string());
        }
        let setting = address
            .conversations
            .iter()
            .find(|c| c.card_key == card_key)
            .ok_or(ERR_AGENT_NOT_FOUND)?;
        if setting.level != level {
            return Err(super::ERR_LEVEL_CHANGED.to_string());
        }
        let record = AcceptedLevel { url: address.url.clone(), level: level.code().to_string() };
        self.settings.save_remote_agent_level(&self.key, &level_key(address_id, card_key), record)
    }
}

#[cfg(test)]
mod tests;
