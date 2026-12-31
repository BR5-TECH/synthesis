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
}
