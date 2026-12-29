/**
 * The text of each follow-up as it first showed to the author, for the session
 * (`DPR-dashboard-proposal-review.md` DPR-FR-OZTN). A later text shows with
 * marks on the page, and the card names the change.
 */
import { useSyncExternalStore } from "react";

export interface ReadText {
  revision: number;
  title: string;
  text: string;
}

const texts = new Map<string, ReadText>();
const listeners = new Set<() => void>();

/** The author reads the follow-up as it is now. */
export function noteFollowUpRead(id: string, read: ReadText): void {
  texts.set(id, read);
  for (const listener of [...listeners]) listener();
}

export function useFollowUpRead(id: string): ReadText | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => texts.get(id) ?? null,
  );
}

/** Forget what the author read. Tests only. */
export function resetFollowUpReadForTest(): void {
  texts.clear();
}
