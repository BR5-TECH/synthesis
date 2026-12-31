//! The operations behind the commands, and what a turn reads: the addresses
//! with the trust, the token, and the settings applied.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::catalog::{read_catalog, LinkError};
use super::config::{self, Address, AgentSetting};
use super::fetch::{self, FetchError, MAX_DOCUMENT_BYTES, READ_LIMIT};
use super::*;
use crate::agent_protocols::{check_secret, check_url, Transport};
use crate::fs::{FsError, RootFs};
use crate::global_settings::{GlobalSettingsStore, RemoteTrust};

const CACHE_DIR: &str = "remote_agents";

/// Why a request can get no token now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoToken {
    /// No request and no token may go to this URL.
    Untrusted,
    /// RDG-FR-OSTJ: the address, the trust, or the token cannot be read now.
    Unreadable,
}

/// The open project and what the operations need of it.
pub struct Context<'a> {
    /// The content root. `project.toml` is read through its synthesis root.
    pub root: RootFs,
    /// The repository machine store.
    pub store: RootFs,
    pub key: String,
    pub settings: &'a GlobalSettingsStore,
    pub tokens: Arc<dyn SecretStore>,
}

/// RMA-FR-IWCV: what the last read of one address gave.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cached {
    pub url: String,
    pub read_at: Option<String>,
    pub error: Option<ReadError>,
    pub agents: Vec<Draft>,
}

/// An agent that can get work now (RMA-FR-LCZM).
#[derive(Clone, Debug)]
pub struct Offered {
    /// The name by which the tool of a turn calls the agent.
    pub id: String,
    pub address_id: String,
    pub address_url: String,
    pub approval: Approval,
    pub agent: Draft,
}

/// RMA-FR-EXUI, RMA-FR-TWQB: the trust of one address on this computer.
#[derive(Clone, Debug, Default)]
pub struct AddressTrust {
    pub trusted: bool,
    origins: Vec<String>,
}

impl AddressTrust {
    pub fn origin(&self, url: &str) -> bool {
        self.trusted && origin_of(url).is_some_and(|o| self.origins.contains(&o))
    }
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.chars().count() >= 60 {
            break;
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        "agent".into()
    } else {
        out
    }
}

/// Whether a link of a record can be read at all: `https` or `http`, with no
/// user information (RMA-FR-HZWM).
pub fn allowed_link(url: &str) -> bool {
    let Ok(mut parsed) = url::Url::parse(url) else { return false };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    parsed.set_query(None);
    parsed.set_fragment(None);
    check_url(Some(parsed.as_str()), Transport::A2aJsonrpc).is_ok()
}

fn read_error(error: FetchError) -> ReadError {
    match error {
        FetchError::Unreachable => ReadError::Unreachable,
        FetchError::Rejected => ReadError::Rejected,
        FetchError::Tls => ReadError::TlsUntrusted,
        FetchError::TimedOut => ReadError::TimedOut,
        // A redirect to the same origin was followed already (RMA-FR-BRNW).
        FetchError::Status(300..=399) => ReadError::Redirected,
        FetchError::Status(_) | FetchError::TooLarge => ReadError::NotACatalog,
    }
}

impl Context<'_> {
    pub fn addresses(&self) -> Result<Vec<Address>, String> {
        config::load(&self.root)
    }

    pub fn address(&self, id: &str) -> Result<Address, String> {
        self.addresses()?
            .into_iter()
            .find(|a| a.id == id)
            .ok_or_else(|| ERR_ADDRESS_NOT_FOUND.to_string())
    }

    pub fn trust_of(&self, address: &Address) -> Result<AddressTrust, String> {
        // RMA-FR-HZWM: a pull can bring any text as a URL.
        if check_url(Some(&address.url), Transport::A2aJsonrpc).is_err() {
            return Ok(AddressTrust::default());
        }
        let records = self.settings.load_remote_agent_trust(&self.key)?;
        Ok(match records.get(&address.id) {
            Some(record) if record.url == address.url => {
                AddressTrust { trusted: true, origins: record.origins.clone() }
            }
            _ => AddressTrust::default(),
        })
    }

    /// The token of a trusted address. An untrusted address has no secret read.
    pub fn token_of(&self, address: &Address) -> Option<String> {
        if !self.trust_of(address).is_ok_and(|t| t.trusted) {
            return None;
        }
        self.tokens.get(&address.id).ok().flatten()
    }

    fn cache_path(id: &str) -> std::path::PathBuf {
        std::path::Path::new(CACHE_DIR).join(format!("{id}.json"))
    }

    /// The last read of the current URL of `address`.
    pub fn cached(&self, address: &Address) -> Cached {
        let read = self.store.read_text(Self::cache_path(&address.id));
        read.ok()
            .and_then(|text| serde_json::from_str::<Cached>(&text).ok())
            .filter(|cached| cached.url == address.url)
            .unwrap_or_else(|| Cached { url: address.url.clone(), ..Cached::default() })
    }

    pub(super) fn store_cache(&self, id: &str, cached: &Cached) -> Result<(), String> {
        let text = serde_json::to_string(cached).map_err(|e| e.to_string())?;
        self.store.write_text_atomic(Self::cache_path(id), &text).map_err(|e| e.to_string())
    }

    fn agent_of(
        address: &Address,
        trust: &AddressTrust,
        has_token: bool,
        draft: &Draft,
    ) -> RemoteAgent {
        let setting = address.setting(&draft.key);
        let origin =
            draft.interface.as_ref().and_then(|i| origin_of(&i.url)).or(draft.link_origin.clone());
        // An untrusted address says so itself, so its agents add no reason.
        let reason = draft.reason.or_else(|| {
            if !trust.trusted {
                return None;
            }
            if draft.interface.as_ref().is_some_and(|i| !trust.origin(&i.url)) {
                Some(Reason::UntrustedHost)
            } else if draft.requires_token && !has_token {
                Some(Reason::NeedsToken)
            } else {
                None
            }
        });
        RemoteAgent {
            key: draft.key.clone(),
            name: draft.name.clone(),
            description: draft.description.clone(),
            card_name: draft.card_name.clone(),
            skill_id: draft.skill_id.clone(),
            input_modes: draft.input_modes.clone(),
            origin,
            binding: draft.interface.as_ref().map(|i| i.binding),
            streaming: draft.streaming,
            enabled: setting.enabled,
            approval: setting.approval,
            reason,
        }
    }

    /// The list of the settings section. `reading` names the addresses that a
    /// read works on now.
    pub fn list(
        &self,
        reading: &std::collections::BTreeSet<String>,
    ) -> Result<Vec<RemoteAgentAddress>, String> {
        self.addresses()?
            .iter()
            .map(|address| {
                let trust = self.trust_of(address)?;
                let has_token = self.token_of(address).is_some();
                let cached = self.cached(address);
                let conversations = self.conversations_of(address, &trust, has_token, &cached)?;
                Ok(RemoteAgentAddress {
                    id: address.id.clone(),
                    url: address.url.clone(),
                    trust: if trust.trusted { Trust::Trusted } else { Trust::Untrusted },
                    origin: origin_of(&address.url).unwrap_or_default(),
                    has_token,
                    error: cached.error,
                    read_at: cached.read_at,
                    reading: reading.contains(&address.id),
                    conversations,
                    agents: cached
                        .agents
                        .iter()
                        .map(|d| Self::agent_of(address, &trust, has_token, d))
                        .collect(),
                })
            })
            .collect()
    }

    /// RMA-FR-LCZM: the agents that can get work now, in list order.
    pub fn offered(&self) -> Result<Vec<Offered>, String> {
        let mut offered: Vec<Offered> = Vec::new();
        for address in self.addresses()? {
            let trust = self.trust_of(&address)?;
            if !trust.trusted {
                continue;
            }
            let has_token = self.token_of(&address).is_some();
            for draft in self.cached(&address).agents {
                let agent = Self::agent_of(&address, &trust, has_token, &draft);
                if !agent.enabled || agent.reason.is_some() || draft.interface.is_none() {
                    continue;
                }
                let base = match &draft.skill_id {
                    Some(skill) => slug(&format!("{} {skill}", draft.card_name)),
                    None => slug(&draft.card_name),
                };
                let mut id = base.clone();
                let mut n = 1;
                while offered.iter().any(|o| o.id == id) {
                    n += 1;
                    id = format!("{base}-{n}");
                }
                offered.push(Offered {
                    id,
                    address_id: address.id.clone(),
                    address_url: address.url.clone(),
                    approval: agent.approval,
                    agent: draft,
                });
            }
        }
        Ok(offered)
    }

    /// RDG-FR-LNPJ: whether a message can go to this agent now.
    pub fn may_send(
        &self,
        address_id: &str,
        agent_key: &str,
        interface_url: &str,
    ) -> Result<(), NoToken> {
        // First, because the list below reads a token that fails as not set.
        self.token_for(address_id, interface_url)?;
        let offered = self.offered().map_err(|_| NoToken::Unreadable)?;
        let listed = offered.iter().any(|o| o.address_id == address_id && o.agent.key == agent_key);
        listed.then_some(()).ok_or(NoToken::Untrusted)
    }

    /// The token for a request to `url`, or why there is none. An address with
    /// no token gives `None` (RMA-FR-TWQB, RDG-FR-OSTJ).
    pub fn token_for(&self, address_id: &str, url: &str) -> Result<Option<String>, NoToken> {
        let address = self
            .addresses()
            .map_err(|_| NoToken::Unreadable)?
            .into_iter()
            .find(|a| a.id == address_id)
            .ok_or(NoToken::Untrusted)?;
        if !self.trust_of(&address).map_err(|_| NoToken::Unreadable)?.origin(url) {
            return Err(NoToken::Untrusted);
        }
        self.tokens.get(&address.id).map_err(|_| NoToken::Unreadable)
    }

    /// RMA-FR-KQTD, RMA-FR-MFEK: add an address that the author typed here.
    /// RMA-FR-SHZC: its token is stored first, so no read goes without it and a
    /// token that can not be stored adds no address.
    pub fn add(&self, url: &str, token: Option<&str>) -> Result<String, String> {
        let url = check_url(Some(url), Transport::A2aJsonrpc).map_err(|_| ERR_INVALID_URL)?;
        let token = token.map(check_secret).transpose().map_err(|_| ERR_TOKEN_MALFORMED)?;
        let id = format!("ra-{}", crate::notes::new_note_id());
        if let Some(token) = &token {
            self.tokens.set(&id, token).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE)?;
        }
        if let Err(error) = config::add(&self.root, &id, &url) {
            if token.is_some() {
                // The id is of no address, so a token that stays is never sent.
                let _ = self.tokens.delete(&id);
            }
            return Err(error);
        }
        if let Err(error) = self.trust(&id, &url, None) {
            let _ = self.remove(&id);
            return Err(error);
        }
        Ok(id)
    }

    pub fn update(&self, id: &str, url: &str) -> Result<(), String> {
        let url = check_url(Some(url), Transport::A2aJsonrpc).map_err(|_| ERR_INVALID_URL)?;
        if self.address(id)?.url == url {
            return Ok(());
        }
        config::set_url(&self.root, id, &url)?;
        self.trust(id, &url, None)
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        config::remove(&self.root, id)?;
        // RMA-FR-EYRV. A vault that can not answer keeps a token that no
        // address names any more.
        let _ = self.tokens.delete(id);
        self.settings.save_remote_agent_trust(&self.key, id, None)?;
        self.settings.remove_remote_agent_levels(&self.key, id)?;
        match self.store.delete_under(self.store.path(), Self::cache_path(id), false) {
            Ok(()) | Err(FsError::NotFound { .. }) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// RMA-FR-GDYU: trust the current URL of an address, or one more origin of
    /// it.
    pub fn trust(&self, id: &str, url: &str, origin: Option<&str>) -> Result<(), String> {
        let address = self.address(id)?;
        if address.url != url {
            return Err(ERR_ADDRESS_CHANGED.to_string());
        }
        for text in [Some(address.url.as_str()), origin].into_iter().flatten() {
            check_url(Some(text), Transport::A2aJsonrpc).map_err(|_| ERR_INVALID_URL)?;
        }
        let records = self.settings.load_remote_agent_trust(&self.key)?;
        let current = records.get(id);
        let mut record = match current.filter(|r| r.url == address.url) {
            Some(record) => record.clone(),
            None => {
                if origin.is_some() {
                    return Err(ERR_ADDRESS_UNTRUSTED.to_string());
                }
                // RMA-FR-EYRV: a trust of a changed URL removes the token.
                if current.is_some() {
                    self.tokens.delete(id).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE)?;
                }
                RemoteTrust { url: address.url.clone(), origins: Vec::new() }
            }
        };
        let added = match origin {
            Some(origin) => origin_of(origin).ok_or(ERR_INVALID_URL)?,
            None => origin_of(&address.url).ok_or(ERR_INVALID_URL)?,
        };
        if !record.origins.contains(&added) {
            record.origins.push(added);
        }
        self.settings.save_remote_agent_trust(&self.key, id, Some(record))
    }

    pub fn set_token(&self, id: &str, token: &str) -> Result<(), String> {
        let address = self.address(id)?;
        if !self.trust_of(&address)?.trusted {
            return Err(ERR_ADDRESS_UNTRUSTED.to_string());
        }
        let token = check_secret(token).map_err(|_| ERR_TOKEN_MALFORMED)?;
        self.tokens.set(id, &token).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())
    }

    pub fn clear_token(&self, id: &str) -> Result<(), String> {
        self.address(id)?;
        self.tokens.delete(id).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())
    }

    pub fn set_setting(&self, id: &str, key: &str, setting: AgentSetting) -> Result<(), String> {
        let address = self.address(id)?;
        let known = address.settings.contains_key(key)
            || self.cached(&address).agents.iter().any(|a| a.key == key);
        if !known {
            return Err(ERR_AGENT_NOT_FOUND.to_string());
        }
        config::set_setting(&self.root, id, key, setting)
    }

    fn fetch_drafts(
        &self,
        address: &Address,
        trust: &AddressTrust,
    ) -> Result<Vec<Draft>, ReadError> {
        let token = self.token_of(address);
        let get = |url: &str| fetch::get(url, token.as_deref(), READ_LIMIT, MAX_DOCUMENT_BYTES);
        let mut linked = |url: &str| -> Result<Vec<u8>, LinkError> {
            if !allowed_link(url) {
                return Err(LinkError::Failed);
            }
            if !trust.origin(url) {
                return Err(LinkError::Untrusted(origin_of(url).unwrap_or_default()));
            }
            get(url).map_err(|_| LinkError::Failed)
        };
        // RMA-FR-XHPO: the URL itself, then the card at the standard path. Many
        // agents protect their base URL and publish the card openly.
        let direct = match get(&address.url) {
            Ok(body) => match read_catalog(&body, &mut linked) {
                Ok(drafts) => return Ok(drafts),
                Err(_) => ReadError::NotACatalog,
            },
            Err(error @ (FetchError::Status(_) | FetchError::Rejected)) => read_error(error),
            Err(error) => return Err(read_error(error)),
        };
        match get(&crate::agent_protocols::card_url(&address.url)) {
            Ok(body) => read_catalog(&body, &mut linked).map_err(|_| direct),
            Err(FetchError::Status(_)) if direct == ReadError::Rejected => Err(direct),
            Err(error @ FetchError::Status(300..=399)) => Err(read_error(error)),
            Err(FetchError::Status(_)) => Err(direct),
            Err(error) => Err(read_error(error)),
        }
    }

    /// RMA-FR-ULMT, RMA-FR-FZAQ: read one address and keep what it gives. An
    /// untrusted address gets no request.
    pub fn read(&self, id: &str) -> Result<Option<Cached>, String> {
        let address = self.address(id)?;
        let trust = self.trust_of(&address)?;
        if !trust.trusted {
            return Ok(None);
        }
        let mut cached = self.cached(&address);
        match self.fetch_drafts(&address, &trust) {
            Ok(agents) => {
                cached = Cached {
                    url: address.url.clone(),
                    read_at: Some(crate::notes::now_rfc3339()),
                    error: None,
                    agents,
                };
            }
            Err(error) => cached.error = Some(error),
        }
        // A read that ends after the address changed is of no use.
        if self.address(id)?.url == address.url {
            self.store_cache(id, &cached)?;
        }
        Ok(Some(cached))
    }
}
