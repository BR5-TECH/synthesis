/**
 * The parts of a plan proposal as the author read them, for the session
 * (`DPR-dashboard-proposal-review.md` DPR-FR-CMZE, DPR-FR-UVNO). The page marks
 * what the agent changed since then, and the card names the parts.
 */
import { useSyncExternalStore } from "react";

import type { MapPlanProposal, MapPlanRow } from "../../types";
import { rowTitle } from "./derive";

interface ReadPart {
  title: string;
  text: string;
  /** Each field, so that a change of the order or of a value counts too. */
  fields: string;
}

/** How a part differs from what the author read. */
export interface PartChange {
  /** The part is new. */
  added: boolean;
  /** The title and the text before, where they are others now. */
  title: string | null;
  text: string | null;
}

const texts = new Map<string, ReadonlyMap<string, ReadPart>>();
const listeners = new Set<() => void>();

/** The author reads the proposal as it is now. */
export function noteRead(proposal: MapPlanProposal, textOf: (row: MapPlanRow) => string): void {
  texts.set(proposal.id, new Map(proposal.rows.map((row) => [row.key, { title: rowTitle(row), text: textOf(row), fields: JSON.stringify(row.fields) }])));
  for (const listener of [...listeners]) listener();
}

/** What the author read, by row key, or null before the page showed. */
export function useReadTexts(proposalId: string): ReadonlyMap<string, ReadPart> | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => texts.get(proposalId) ?? null,
  );
}

/** The parts that wait and that the agent added or changed after the author read the proposal. */
export function changedRows(held: MapPlanProposal, read: ReadonlyMap<string, ReadPart> | null, textOf: (row: MapPlanRow) => string): Map<string, PartChange> {
  const out = new Map<string, PartChange>();
  for (const row of read ? held.rows : []) {
    if (row.state !== "waiting") continue;
    const before = read?.get(row.key);
    if (!before) out.set(row.key, { added: true, title: null, text: null });
    else if (before.fields !== JSON.stringify(row.fields)) {
      const [title, text] = [rowTitle(row), textOf(row)];
      out.set(row.key, { added: false, title: before.title === title ? null : before.title, text: before.text === text ? null : before.text });
    }
  }
  return out;
}

/** Forget what the author read. Tests only. */
export function resetReadTextsForTest(): void {
  texts.clear();
}
