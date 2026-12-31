// Remote agents (`../../specifications/core/RMA-remote-agents.md`): the records
// of the addresses and of the agents behind them.

export type RemoteAgentApproval = "ask" | "auto";

export type RemoteAgentReason =
  | "no_binding"
  | "protocol_version_unsupported"
  | "auth_unsupported"
  | "needs_token"
  | "untrusted_host"
  | "invalid_interface_url"
  | "no_a2a_card"
  | "digest_mismatch"
  | "card_unreadable";

export type RemoteAgentReadError =
  | "unreachable"
  | "rejected"
  | "tls_untrusted"
  | "timed_out"
  | "redirected"
  | "not_a_catalog";

export interface RemoteAgent {
  key: string;
  name: string;
  description: string;
  cardName: string;
  skillId: string | null;
  inputModes: string[];
  /** The origin of its interface, or of the linked card that was not read. */
  origin: string | null;
  binding: "HTTP+JSON" | "JSONRPC" | null;
  streaming: boolean;
  enabled: boolean;
  approval: RemoteAgentApproval;
  reason: RemoteAgentReason | null;
}

/** RAC-FR-XDSM: what a remote agent can ask for in a conversation. */
export type RemoteConversationLevel = "talk" | "read" | "propose";

/** RAC-FR-BGYX, RAC-FR-XZIY: why a remote agent can not answer. */
export type RemoteConversationReason =
  | "address_untrusted"
  | "untrusted_host"
  | "needs_token"
  | "auth_unsupported"
  | "not_listed"
  | "no_agui"
  | "agui_version_unsupported"
  | "invalid_agui_url"
  | "card_unreadable"
  | "not_read"
  | "nickname_taken";

/** The conversation settings of one card of an address. */
export interface RemoteConversation {
  cardKey: string;
  cardName: string;
  enabled: boolean;
  nickname: string;
  title: string;
  /** The level of the definition. */
  level: RemoteConversationLevel;
  /** RAC-FR-XZPM: the level that applies on this computer. */
  effectiveLevel: RemoteConversationLevel;
  aguiVersion: "1.0" | "1.1" | null;
  origin: string | null;
  reason: RemoteConversationReason | null;
}

/** What "set remote conversation" stores. */
export type RemoteConversationSetting = Pick<
  RemoteConversation,
  "enabled" | "nickname" | "title" | "level"
>;

export interface RemoteAgentAddress {
  id: string;
  url: string;
  trust: "trusted" | "untrusted";
  origin: string;
  hasToken: boolean;
  error: RemoteAgentReadError | null;
  readAt: string | null;
  reading: boolean;
  agents: RemoteAgent[];
  conversations: RemoteConversation[];
}
