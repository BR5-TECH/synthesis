//! The remote part of a delegation record (RDG-FR-IYBD): what was sent, what
//! came back, and the protocol state that a restart needs.

use serde::{Deserialize, Serialize};

use crate::agent_conversations::ConversationOrigin;
use crate::remote_agents::Binding;

/// RDG-FR-BIVT: whether a message waits for the author.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MessageApproval {
    NotNeeded,
    Waiting,
    Approved,
    Refused,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SentFile {
    pub path: String,
    pub size: u64,
}

/// One message to a remote agent, sent or waiting.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteMessage {
    pub brief: String,
    pub files: Vec<SentFile>,
    pub approval: MessageApproval,
    /// Set before the send starts, so a restart never sends a second time.
    pub sent_at: Option<String>,
}

/// RDG-FR-EOQL: why a remote task failed.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RemoteCause {
    Unreachable,
    Rejected,
    TlsUntrusted,
    TimedOut,
    ProtocolError,
    AuthRequired,
    RemoteFailed,
    ConnectionLost,
    Expired,
    NotOffered,
    StoreFailed,
    /// The trust or the token of the address cannot be read (RDG-FR-OSTJ).
    AccessUnavailable,
}

impl RemoteCause {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unreachable => "unreachable",
            Self::Rejected => "rejected",
            Self::TlsUntrusted => "tls_untrusted",
            Self::TimedOut => "timed_out",
            Self::ProtocolError => "protocol_error",
            Self::AuthRequired => "auth_required",
            Self::RemoteFailed => "remote_failed",
            Self::ConnectionLost => "connection_lost",
            Self::Expired => "expired",
            Self::NotOffered => "not_offered",
            Self::StoreFailed => "store_failed",
            Self::AccessUnavailable => "access_unavailable",
        }
    }
}

/// One returned file. Its bytes are in the repository machine store, or behind
/// `url` on a host that this computer does not fetch from by itself.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFile {
    pub id: String,
    pub name: String,
    pub media_type: String,
    pub size: Option<u64>,
    pub host: Option<String>,
}

/// RDG-FR-ODDD: the returned files that are not kept, by reason.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NotKept {
    /// Larger than one returned file can be.
    pub too_large: u32,
    /// Data that does not decode, or a URL with no host.
    pub unreadable: u32,
    /// More than one task keeps.
    pub over_limit: u32,
}

impl NotKept {
    pub fn total(self) -> u32 {
        self.too_large + self.unreadable + self.over_limit
    }
}

/// What a restart needs to follow a task. No surface gets it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Protocol {
    pub interface_url: String,
    pub binding: Binding,
    pub tenant: Option<String>,
    pub streaming: bool,
    pub skill_id: Option<String>,
    pub input_modes: Vec<String>,
    pub remote_task_id: Option<String>,
    pub context_id: Option<String>,
    /// The URLs of the files that are not fetched yet, by file id.
    pub file_urls: std::collections::BTreeMap<String, String>,
    /// Where the report of a background job goes.
    pub origin: ConversationOrigin,
    /// The comment of the application that reports the settled job.
    pub report_comment_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTask {
    pub address_id: String,
    pub agent_key: String,
    pub agent_name: String,
    /// The origin of the remote agent.
    pub destination: String,
    pub messages: Vec<RemoteMessage>,
    /// RDG-FR-GTAH: no turn waits for the task.
    pub background: bool,
    pub question: Option<String>,
    pub cause: Option<RemoteCause>,
    /// Text of the remote agent about a failure. Untrusted data.
    pub detail: Option<String>,
    pub files: Vec<RemoteFile>,
    #[serde(default)]
    pub not_kept: NotKept,
    /// A turn answered the settled state of this background job.
    #[serde(default)]
    pub reported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<Protocol>,
}

impl RemoteTask {
    pub fn was_sent(&self) -> bool {
        self.messages.iter().any(|m| m.sent_at.is_some())
    }
}
