/**
 * Remote agents (`RMA-remote-agents.md`): the addresses of the project, their
 * trust and tokens on this computer, and the settings of each agent.
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under. Each
 * command that changes something answers the list of addresses.
 */
import type { UnlistenFn } from "@tauri-apps/api/event";
import { listenProject } from "../projectEvents";
import { invoke } from "./invoke";
import type {
  RemoteAgentAddress,
  RemoteAgentApproval,
  RemoteConversationLevel,
  RemoteConversationSetting,
} from "../types";

/** RAS-FR-LEAN: the event of a changed list. */
export const REMOTE_AGENTS_CHANGED = "remote-agents-changed";

export const onRemoteAgentsChanged = (handler: () => void): Promise<UnlistenFn> =>
  listenProject<null>(REMOTE_AGENTS_CHANGED, () => handler());

export const listRemoteAgentAddresses = () =>
  invoke<RemoteAgentAddress[]>("list_remote_agent_addresses");

/**
 * RMA-FR-SHZC: `token` is null for an address with no token. Rejects with
 * `invalid_url`, `duplicate_url`, `token_malformed`, or `keychain_unavailable`.
 */
export const addRemoteAgentAddress = (url: string, token: string | null) =>
  invoke<RemoteAgentAddress[]>("add_remote_agent_address", { url, token });

export const updateRemoteAgentAddress = (addressId: string, url: string) =>
  invoke<RemoteAgentAddress[]>("update_remote_agent_address", { addressId, url });

export const removeRemoteAgentAddress = (addressId: string) =>
  invoke<RemoteAgentAddress[]>("remove_remote_agent_address", { addressId });

export const refreshRemoteAgents = () =>
  invoke<RemoteAgentAddress[]>("refresh_remote_agents");

/** `origin: null` trusts the address; an origin trusts one more host of it. */
export const trustRemoteAgentAddress = (addressId: string, url: string, origin: string | null) =>
  invoke<RemoteAgentAddress[]>("trust_remote_agent_address", { addressId, url, origin });

export const setRemoteAgentToken = (addressId: string, token: string) =>
  invoke<RemoteAgentAddress[]>("set_remote_agent_token", { addressId, token });

export const clearRemoteAgentToken = (addressId: string) =>
  invoke<RemoteAgentAddress[]>("clear_remote_agent_token", { addressId });

export const setRemoteAgentSetting = (
  addressId: string,
  key: string,
  enabled: boolean,
  approval: RemoteAgentApproval,
) =>
  invoke<RemoteAgentAddress[]>("set_remote_agent_setting", {
    addressId,
    key,
    enabled,
    approval,
  });

/** RAC-FR-XDSM. Rejects with a `nickname_*` code or `no_agui`. */
export const setRemoteConversation = (
  addressId: string,
  cardKey: string,
  { enabled, nickname, title, level }: RemoteConversationSetting,
) =>
  invoke<RemoteAgentAddress[]>("set_remote_conversation", {
    addressId,
    cardKey,
    enabled,
    nickname,
    title,
    level,
  });

/** RAC-FR-MVLA. Rejects with `level_changed` or `address_untrusted`. */
export const acceptRemoteConversationLevel = (
  addressId: string,
  cardKey: string,
  level: RemoteConversationLevel,
) =>
  invoke<RemoteAgentAddress[]>("accept_remote_conversation_level", { addressId, cardKey, level });
