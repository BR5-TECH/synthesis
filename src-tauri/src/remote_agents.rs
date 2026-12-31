//! Remote agents (`RMA-remote-agents.md`): the addresses of a project, the
//! cards and OASF records behind them, the agents they give, their settings,
//! and the trust and token that each computer holds. The work that goes to an
//! agent belongs to `crate::remote_delegation`.

pub mod card;
pub mod catalog;
pub mod commands;
pub mod config;
pub mod conversation;
pub mod conversation_roster;
pub mod fetch;
pub mod operations;

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ai_shared::SecretStore;

pub const ERR_NO_PROJECT_OPEN: &str = "no_project_open";
pub const ERR_INVALID_URL: &str = "invalid_url";
pub const ERR_DUPLICATE_URL: &str = "duplicate_url";
pub const ERR_ADDRESS_NOT_FOUND: &str = "address_not_found";
pub const ERR_ADDRESS_CHANGED: &str = "address_changed";
pub const ERR_ADDRESS_UNTRUSTED: &str = "address_untrusted";
pub const ERR_AGENT_NOT_FOUND: &str = "agent_not_found";
pub const ERR_TOKEN_MALFORMED: &str = "token_malformed";
pub const ERR_KEYCHAIN_UNAVAILABLE: &str = "keychain_unavailable";
pub const ERR_NO_AGUI: &str = "no_agui";
pub const ERR_LEVEL_CHANGED: &str = "level_changed";

/// The event of a changed list, for the settings section.
pub const CHANGED_EVENT: &str = "remote-agents-changed";

/// The A2A binding of an interface (RMA-FR-OGBY).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Binding {
    #[serde(rename = "HTTP+JSON")]
    HttpJson,
    #[serde(rename = "JSONRPC")]
    JsonRpc,
}

/// The chosen interface of a card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Interface {
    pub url: String,
    pub binding: Binding,
    pub tenant: Option<String>,
    pub version: String,
}

/// RAC-FR-TCIA: the AG-UI interface of a card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AguiInterface {
    pub url: String,
    /// `1.0` or `1.1`.
    pub version: String,
}

/// RAC-FR-XZIY, RAC-FR-ALIZ: what a card gives a conversation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardConversation {
    pub card_key: String,
    pub interface: Option<AguiInterface>,
    /// Why the card can not take part, where the card itself says so.
    pub reason: Option<conversation::Unavailable>,
    pub requires_token: bool,
}

/// RMA-FR-ANXE, RMA-FR-NJBS: why an agent can not be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    NoBinding,
    ProtocolVersionUnsupported,
    AuthUnsupported,
    NeedsToken,
    UntrustedHost,
    InvalidInterfaceUrl,
    NoA2aCard,
    DigestMismatch,
    CardUnreadable,
}

/// One agent as a read of an address gives it, before the settings and the
/// trust of this computer apply.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub key: String,
    pub name: String,
    pub description: String,
    pub card_name: String,
    pub skill_id: Option<String>,
    pub input_modes: Vec<String>,
    pub output_modes: Vec<String>,
    pub interface: Option<Interface>,
    pub streaming: bool,
    pub requires_token: bool,
    /// A reason that the card itself gives. The reasons of trust and token are
    /// added when the list is made.
    pub reason: Option<Reason>,
    /// The origin of a linked card that was not read, because this computer
    /// does not trust it (RMA-FR-TWQB).
    pub link_origin: Option<String>,
    /// The part of the card that serves conversations (RAC-FR-QGJE).
    #[serde(default)]
    pub conversation: CardConversation,
}

/// RMA-FR-YBDR: whether a message to an agent waits for the author.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Approval {
    #[default]
    Ask,
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    Trusted,
    Untrusted,
}

/// Why the last read of an address gave nothing (RMA-FR-ULMT).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadError {
    Unreachable,
    Rejected,
    TlsUntrusted,
    TimedOut,
    /// A redirect to another origin, for example from `http` to `https`.
    Redirected,
    NotACatalog,
}

impl ReadError {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unreachable => "unreachable",
            Self::Rejected => "rejected",
            Self::TlsUntrusted => "tls_untrusted",
            Self::TimedOut => "timed_out",
            Self::Redirected => "redirected",
            Self::NotACatalog => "not_a_catalog",
        }
    }
}

/// One agent as the settings section and a turn see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAgent {
    pub key: String,
    pub name: String,
    pub description: String,
    pub card_name: String,
    pub skill_id: Option<String>,
    pub input_modes: Vec<String>,
    pub origin: Option<String>,
    pub binding: Option<Binding>,
    pub streaming: bool,
    pub enabled: bool,
    pub approval: Approval,
    pub reason: Option<Reason>,
}

/// One address as the settings section sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAgentAddress {
    pub id: String,
    pub url: String,
    pub trust: Trust,
    pub origin: String,
    pub has_token: bool,
    pub error: Option<ReadError>,
    pub read_at: Option<String>,
    pub reading: bool,
    pub agents: Vec<RemoteAgent>,
    /// The cards of the address as conversations see them (RAC-FR-QGJE).
    pub conversations: Vec<conversation::RemoteConversation>,
}

/// The origin of a URL: scheme, host, and port (RMA-FR-GDYU).
pub fn origin_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    parsed.host()?;
    Some(parsed.origin().ascii_serialization())
}

/// The vault of the address tokens (RMA-FR-NAIL), one object per project.
pub struct TokenVault {
    vault: Arc<crate::secret_vault::Vault>,
    project_key: String,
}

impl TokenVault {
    pub fn new(vault: Arc<crate::secret_vault::Vault>, project_key: &str) -> Self {
        Self { vault, project_key: project_key.to_string() }
    }

    fn path(&self, address_id: &str) -> crate::secret_vault::SecretPath {
        crate::secret_vault::path(&[
            "projects",
            &self.project_key,
            "remote_agents",
            address_id,
            "bearer",
        ])
    }
}

fn unavailable(error: crate::secret_vault::VaultError) -> crate::ai_shared::SecretUnavailable {
    crate::ai_shared::SecretUnavailable(error.code().to_string())
}

impl SecretStore for TokenVault {
    fn set(&self, id: &str, secret: &str) -> Result<(), crate::ai_shared::SecretUnavailable> {
        let mutation =
            crate::secret_vault::Mutation::Set { path: self.path(id), secret: secret.to_string() };
        self.vault.apply_secret_mutations(&[mutation]).map_err(unavailable)
    }

    fn get(&self, id: &str) -> Result<Option<String>, crate::ai_shared::SecretUnavailable> {
        self.vault.read_secret(&self.path(id)).map_err(unavailable)
    }

    fn delete(&self, id: &str) -> Result<(), crate::ai_shared::SecretUnavailable> {
        let mutation = crate::secret_vault::Mutation::Remove { path: self.path(id) };
        self.vault.apply_secret_mutations(&[mutation]).map_err(unavailable)
    }
}

/// Makes the token store of one project. A test gives an in-memory one.
pub type TokenStoreOf = Arc<dyn Fn(&str) -> Arc<dyn SecretStore> + Send + Sync>;

/// The state of one open project: the addresses that a read works on now.
pub struct RemoteAgents {
    /// `true` where a change came during the read, so one more read follows
    /// (RMA-FR-DKIS).
    reading: std::sync::Mutex<std::collections::BTreeMap<String, bool>>,
    pub(crate) tokens: TokenStoreOf,
}

impl Default for RemoteAgents {
    fn default() -> Self {
        Self::new(Arc::new(|key| {
            Arc::new(TokenVault::new(crate::secret_vault::global(), key)) as Arc<dyn SecretStore>
        }))
    }
}

impl RemoteAgents {
    pub fn new(tokens: TokenStoreOf) -> Self {
        Self { reading: Default::default(), tokens }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeMap<String, bool>> {
        self.reading.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The addresses that a read works on now.
    pub fn reading(&self) -> std::collections::BTreeSet<String> {
        self.lock().keys().cloned().collect()
    }

    /// Whether the caller must run the read of `id`. Where one runs already,
    /// it reads one more time.
    pub fn claim_read(&self, id: &str) -> bool {
        match self.lock().entry(id.to_string()) {
            std::collections::btree_map::Entry::Vacant(free) => {
                free.insert(false);
                true
            }
            std::collections::btree_map::Entry::Occupied(mut busy) => {
                *busy.get_mut() = true;
                false
            }
        }
    }

    /// Run the claimed read of `id`, and run it again while a change came
    /// during it.
    pub fn run_read(&self, id: &str, mut read: impl FnMut()) {
        loop {
            read();
            let mut reading = self.lock();
            match reading.get_mut(id) {
                Some(again) if *again => *again = false,
                _ => {
                    reading.remove(id);
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
