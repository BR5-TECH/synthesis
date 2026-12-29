/**
 * The text of each part of a plan proposal as the author read it, for the
 * session (`DPR-dashboard-proposal-review.md` DPR-FR-CMZE, DPR-FR-UVNO). The
 * page marks what the agent changed since then, and the card names the parts.
 */
import { useSyncExternalStore } from "react";

import type { MapPlanProposal } from "../../types";

const texts = new Map<string, ReadonlyMap<string, string>>();
const listeners = new Set<() => void>();

/** The author reads the proposal as it is now. */
export function noteRead(proposal: MapPlanProposal, textOf: (row: MapPlanProposal["rows"][number]) => string): void {
  texts.set(proposal.id, new Map(proposal.rows.map((row) => [row.key, textOf(row)])));
  for (const listener of [...listeners]) listener();
}

/** The texts that the author read, by row key, or null before the page showed. */
export function useReadTexts(proposalId: string): ReadonlyMap<string, string> | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => texts.get(proposalId) ?? null,
  );
}

/** The parts that wait and whose text the agent changed after the author read it. A new part has no text to compare. */
export function changedRows(held: MapPlanProposal, read: ReadonlyMap<string, string> | null, textOf: (row: MapPlanProposal["rows"][number]) => string): Map<string, string> {
  const out = new Map<string, string>();
  for (const row of read ? held.rows : []) {
    const before = read?.get(row.key);
    if (row.state === "waiting" && before !== undefined && before !== textOf(row)) out.set(row.key, before);
  }
  return out;
}

/** Forget what the author read. Tests only. */
export function resetReadTextsForTest(): void {
  texts.clear();
}
