/**
 * The open batch decision of the window (`BTD-batch-decision.md` BTD-FR-ZBAB,
 * BTD-FR-GKYS): the change requests that the open names, or null while the
 * modal is closed.
 *
 * The opens come from the decision inbox and the work queue, several layers
 * below the place that mounts the modal, so the request is held here.
 */
import { useSyncExternalStore } from "react";

import { logInfo } from "../logging";
import type { GoScope } from "../types";

export interface BatchDecisionRequest {
  /** A counter, so two opens never share a key. */
  id: number;
  /** The ready items to start, where the window opened with them alone. */
  itemIds: string[];
  /** BTD-FR-ZBAB: the Go that the window shows, or null for a start of ready items. */
  go: GoRequest | null;
}

/** BTD-FR-UKLN: a Go on a scope, with its name in words. */
export interface GoRequest {
  scope: GoScope;
  name: string;
  /**
   * The name and the text of each row of a package, by row key. The proposal
   * holds them, with the draft edits of the author.
   */
  texts?: ReadonlyMap<string, { name: string; text: string }>;
  /** The milestone that a package also creates, by its title. */
  milestone?: string;
  /** The milestone of the plan that a package goes to, for its limit. */
  milestoneId?: string;
}

let current: BatchDecisionRequest | null = null;
let nextId = 1;
const listeners = new Set<() => void>();

function emit(): void {
  for (const listener of listeners) listener();
}

/** BTD-FR-ZBAB: open the modal on the change requests of `itemIds`. */
export function openBatchDecision(itemIds: string[]): void {
  if (itemIds.length === 0) return;
  current = { id: nextId++, itemIds: [...itemIds], go: null };
  logInfo(["frontend"], "batch decision opened", { count: itemIds.length });
  emit();
}

/** BTD-FR-ZBAB: open the Go window on a scope. */
export function openGo(go: GoRequest): void {
  current = { id: nextId++, itemIds: [], go };
  logInfo(["frontend"], "go window opened", { scope: go.scope.kind });
  emit();
}

/** Close the modal. */
export function closeBatchDecision(): void {
  if (current === null) return;
  current = null;
  emit();
}

export function batchDecisionRequest(): BatchDecisionRequest | null {
  return current;
}

/** The open request, or null while the modal is closed. */
export function useBatchDecision(): BatchDecisionRequest | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    batchDecisionRequest,
    batchDecisionRequest,
  );
}

/** Forget the request. Tests only. */
export function resetBatchDecisionForTest(): void {
  current = null;
  nextId = 1;
}
