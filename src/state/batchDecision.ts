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

export interface BatchDecisionRequest {
  /** A counter, so two opens never share a key. */
  id: number;
  itemIds: string[];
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
  current = { id: nextId++, itemIds: [...itemIds] };
  logInfo(["frontend"], "batch decision opened", { count: itemIds.length });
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
