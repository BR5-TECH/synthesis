/**
 * INB-FR-LFYP: a queue proposal row of the decision inbox focuses the card of
 * the proposal in the Factory Floor (`FFL-factory-floor.md` FFL-FR-KHTZ).
 *
 * The inbox records the request. The Floor column shows itself, and the card
 * of the proposal takes the focus once and clears the request.
 */
import { useSyncExternalStore } from "react";

import { logDebug } from "../logging";

let requested: string | null = null;
let version = 0;
const listeners = new Set<() => void>();

function emit(): void {
  version += 1;
  for (const listener of listeners) listener();
}

/** Ask the Factory Floor to focus the card of `proposalId`. */
export function requestQueueProposalFocus(proposalId: string): void {
  requested = proposalId;
  logDebug(["frontend"], "queue proposal focus requested", { proposalId });
  emit();
}

/** The proposal whose card waits for the focus, or null. */
export function requestedQueueProposal(): string | null {
  return requested;
}

/** The card took the focus. */
export function clearQueueProposalFocus(proposalId: string): void {
  if (requested !== proposalId) return;
  requested = null;
  emit();
}

/** A counter that moves with each request, for a column that is open. */
export function useQueueProposalFocusVersion(): number {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => version,
  );
}

/** Forget the request. Tests only. */
export function resetQueueProposalFocusForTest(): void {
  requested = null;
  version = 0;
}
