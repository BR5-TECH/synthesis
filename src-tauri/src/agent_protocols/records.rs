//! The stored and the outbound shapes of a protocol agent backend
//! (`PAB-protocol-agent-backends.md`, "Contract surface").

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// PAB-FR-KQWT: the protocol a backend speaks.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    #[default]
    A2a,
    Acp,
}

impl Protocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Protocol::A2a => "a2a",
            Protocol::Acp => "acp",
        }
    }
}

/// PAB-FR-MZRA: how a backend is reached.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    #[default]
    A2aJsonrpc,
    AcpStdio,
    AcpWebsocket,
    AcpHttp,
}

impl Transport {
    pub fn as_str(self) -> &'static str {
        match self {
            Transport::A2aJsonrpc => "a2a_jsonrpc",
            Transport::AcpStdio => "acp_stdio",
            Transport::AcpWebsocket => "acp_websocket",
            Transport::AcpHttp => "acp_http",
        }
    }

    /// PAB-FR-MZRA: the protocol this transport belongs to.
    pub fn protocol(self) -> Protocol {
        match self {
            Transport::A2aJsonrpc => Protocol::A2a,
            _ => Protocol::Acp,
        }
    }

    /// PAB-FR-DHXN: whether the transport reaches a URL.
    pub fn is_remote(self) -> bool {
        self != Transport::AcpStdio
    }
}

/// PAB-FR-HBOP: how code reaches the agent.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CodeExchange {
    #[default]
    ServedWorkspace,
    GitBranch,
}

impl CodeExchange {
    pub fn as_str(self) -> &'static str {
        match self {
            CodeExchange::ServedWorkspace => "served_workspace",
            CodeExchange::GitBranch => "git_branch",
        }
    }
}

/// PAB-FR-OWCZ: how an ACP permission request is answered.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PermissionPolicy {
    AllowInScope,
    #[default]
    AskAuthor,
}

/// PAB-FR-SJLE: the kinds of authentication this build knows.
pub const AUTH_NONE: &str = "none";
pub const AUTH_BEARER: &str = "bearer";

/// PAB-FR-SJLE / PAB-FR-QXIR: the stored authentication, a tagged union keyed
/// by `kind`. A kind this build does not know is kept with every other field
/// it carries, so a newer build's record survives a write by this one.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct StoredAuth {
    pub kind: String,
    #[serde(flatten)]
    pub other: BTreeMap<String, toml::Value>,
}

impl Default for StoredAuth {
    fn default() -> Self {
        StoredAuth { kind: AUTH_NONE.to_string(), other: BTreeMap::new() }
    }
}

impl StoredAuth {
    pub fn of_kind(kind: &str) -> Self {
        StoredAuth { kind: kind.to_string(), other: BTreeMap::new() }
    }

    /// PAB-FR-QXIR: whether this build knows the kind.
    pub fn is_known(&self) -> bool {
        self.kind == AUTH_NONE || self.kind == AUTH_BEARER
    }

    pub fn is_bearer(&self) -> bool {
        self.kind == AUTH_BEARER
    }
}

/// PAB-FR-ZBRD / PAB-FR-GKMY: one stage a backend serves.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct StageBinding {
    pub skill_id: Option<String>,
}

/// PAB-FR-ZBRD: the two stage entries. `None` means the stage is not served.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Stages {
    pub work: Option<StageBinding>,
    pub review: Option<StageBinding>,
}

impl Stages {
    pub fn get(&self, stage: &str) -> Option<&StageBinding> {
        match stage {
            "work" => self.work.as_ref(),
            // PAB-FR-FUAV: a drift turn uses the binding of the review.
            "review" | "drift_check" => self.review.as_ref(),
            _ => None,
        }
    }
}

/// PAB-FR-YIRK: the first supported JSON-RPC interface of a card.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct CardInterface {
    pub url: String,
    pub protocol_version: String,
    pub tenant: Option<String>,
}

/// PAB-FR-YIRK: one skill of a card.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct CardSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
    pub input_modes: Vec<String>,
    pub output_modes: Vec<String>,
}

/// PAB-FR-YIRK: what a successful A2A verification stores. No credential.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct A2aCardSummary {
    pub name: String,
    pub description: String,
    pub version: String,
    pub streaming: bool,
    pub default_input_modes: Vec<String>,
    pub default_output_modes: Vec<String>,
    pub security_scheme_types: Vec<String>,
    /// A table, so it is declared after every scalar for TOML.
    pub interface: CardInterface,
    pub skills: Vec<CardSkill>,
}

/// PAB-FR-SDWL: one sign-in method an ACP agent names. Never called.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct AuthMethod {
    pub id: String,
    pub name: String,
}

/// PAB-FR-SDWL: what a successful ACP verification stores.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct AcpAgentSummary {
    pub name: String,
    pub title: Option<String>,
    pub version: Option<String>,
    pub protocol_version: u32,
    pub load_session: bool,
    pub resume_session: bool,
    pub close_session: bool,
    pub auth_methods: Vec<AuthMethod>,
}

/// PAB-FR-WMQE: the one warning a record carries.
pub const WARNING_AUTH_SCHEME_MISMATCH: &str = "auth_scheme_mismatch";

/// The persisted half of a backend (GSS-FR-QBNL). It holds no secret.
///
/// Field order is load-bearing for TOML: every scalar and array of scalars is
/// declared before the tables.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct ProtocolBackendRecord {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub transport: Transport,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub command: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub env_vars: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub masked_hint: Option<String>,
    pub code_exchange: CodeExchange,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_image: Option<String>,
    pub permission_policy: PermissionPolicy,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_at: Option<String>,
    pub auth: StoredAuth,
    pub stages: Stages,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<A2aCardSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<AcpAgentSummary>,
}

/// PAB-FR-ZOVN: a backend's state, derived on read.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BackendState {
    #[default]
    Unverified,
    Verified,
    KeyUnavailable,
    AuthUnsupported,
}

impl BackendState {
    pub fn as_str(self) -> &'static str {
        match self {
            BackendState::Unverified => "unverified",
            BackendState::Verified => "verified",
            BackendState::KeyUnavailable => "key_unavailable",
            BackendState::AuthUnsupported => "auth_unsupported",
        }
    }
}

/// PAB-FR-FUAV: why a backend does not serve a stage.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SuitabilityCause {
    NotVerified,
    StageNotBound,
    SkillMissing,
    StreamingUnsupported,
}

/// PAB-FR-FUAV: whether a backend serves one stage, and the first cause where
/// it does not.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Suitability {
    pub serves: bool,
    pub cause: Option<SuitabilityCause>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct StageSuitability {
    pub work: Suitability,
    pub review: Suitability,
}

/// The `auth` of the outbound record: the kind alone, never a secret.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct AuthKind {
    pub kind: String,
}

/// `key_state` of the outbound record (PAB contract surface).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KeyState {
    Set,
    #[default]
    Unset,
    Unavailable,
}

/// The one representation of a backend that crosses the IPC boundary. It
/// carries no secret beyond `masked_hint` (PAB-FR-MYFC).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ProtocolBackend {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub transport: Transport,
    pub url: Option<String>,
    pub image: Option<String>,
    pub command: Vec<String>,
    pub env_vars: Vec<String>,
    pub auth: AuthKind,
    pub key_state: KeyState,
    pub masked_hint: Option<String>,
    pub code_exchange: CodeExchange,
    pub workspace_image: Option<String>,
    pub permission_policy: PermissionPolicy,
    pub stages: Stages,
    pub suitability: StageSuitability,
    pub state: BackendState,
    pub warnings: Vec<String>,
    pub verified_at: Option<String>,
    pub card: Option<A2aCardSummary>,
    pub agent: Option<AcpAgentSummary>,
}

/// The `auth` of a verification config. `secret` is the one place a bearer
/// secret enters the backend.
#[derive(Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ConfigAuth {
    pub kind: String,
    pub secret: Option<String>,
}

/// PAB contract surface: `ProtocolBackendConfig`. Deserialize-only, and
/// `Debug` is hand-rolled, so the secret is never rendered (PAB-FR-MYFC).
#[derive(Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ProtocolBackendConfig {
    pub protocol: Protocol,
    pub transport: Transport,
    pub url: Option<String>,
    pub image: Option<String>,
    pub command: Option<Vec<String>>,
    pub env_vars: Option<Vec<String>>,
    pub auth: ConfigAuth,
}

impl std::fmt::Debug for ProtocolBackendConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProtocolBackendConfig")
            .field("protocol", &self.protocol)
            .field("transport", &self.transport)
            .field("auth_kind", &self.auth.kind)
            .field("new_secret", &self.auth.secret.is_some())
            .finish()
    }
}

/// PAB contract surface: `ProtocolBackendSettings`. Each absent field keeps
/// its stored value.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ProtocolBackendSettings {
    pub name: Option<String>,
    pub stages: Option<Stages>,
    pub permission_policy: Option<PermissionPolicy>,
    pub code_exchange: Option<CodeExchange>,
    /// `""` clears it.
    pub workspace_image: Option<String>,
}
