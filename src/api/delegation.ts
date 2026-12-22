/**
 * Delegated work (`../../specifications/core/DLG-agent-delegation.md`) and the
 * delegation settings (PSS-FR-RBDQ): the commands and the change event.
 */
import type { UnlistenFn } from "@tauri-apps/api/event";
import { listenProject } from "../projectEvents";
import { invoke } from "./invoke";
import type { Delegation, DelegationSettings } from "../types";

/** DLG-FR-FXKB: the event of a changed record. */
export const DELEGATION_CHANGED = "delegation-changed";

export const onDelegationChanged = (
  handler: (record: Delegation) => void,
): Promise<UnlistenFn> =>
  listenProject<Delegation>(DELEGATION_CHANGED, (ev) => handler(ev.payload));

/** DLG-FR-FXKB: the records of one discussion, oldest first. */
export const listDelegations = (discussionId: string) =>
  invoke<Delegation[]>("list_delegations", { discussionId });

/** DLG-FR-KWYI: cancel one task and no other. */
export const cancelDelegatedTask = (delegationId: string, taskId: string) =>
  invoke<Delegation>("cancel_delegated_task", { delegationId, taskId });

/** DLG-FR-KWYI: cancel every task of one delegation that is not ended. */
export const cancelDelegation = (delegationId: string) =>
  invoke<Delegation>("cancel_delegation", { delegationId });

export const loadDelegationSettings = () =>
  invoke<DelegationSettings>("load_delegation_settings");

/** Rejects with `time_limit_out_of_range` outside 30 to 3600 seconds. */
export const saveDelegationSettings = (settings: DelegationSettings) =>
  invoke<DelegationSettings>("save_delegation_settings", { settings });
