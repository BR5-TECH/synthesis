/**
 * The text of each answer that a model writes now (`LVT-live-text.md`,
 * `CTA-comment-agent-turns.md` CTA-FR-YSNS). It is a preview: the stored comment
 * replaces it, and nothing here is kept, quoted, or spoken.
 */
import { useSyncExternalStore } from "react";

import { logDebug } from "../logging";
import type { LiveBatch } from "../types";

interface Live {
  /** LVT-FR-STNQ: the number that the next batch must have. */
  next: number;
  /** A batch is missing, so the run shows no text any more. */
  cut: boolean;
  text: string;
}

const runs = new Map<string, Live>();
const listeners = new Map<string, Set<() => void>>();

function put(turnId: string, live: Live | null): void {
  const before = runs.get(turnId)?.text ?? "";
  if (live) runs.set(turnId, live);
  else runs.delete(turnId);
  if ((live?.text ?? "") !== before) listeners.get(turnId)?.forEach((listener) => listener());
}

/** The text of a message after one event of it. */
function textAfter(text: string, event: LiveBatch["events"][number]): string {
  switch (event.type) {
    case "TEXT_MESSAGE_START":
      return "";
    case "TEXT_MESSAGE_CONTENT":
      return text + event.delta;
    // LVT-FR-EBJJ: what the turn set aside goes. The snapshot holds no message.
    case "MESSAGES_SNAPSHOT":
      return "";
    default:
      return text;
  }
}

/** Fold one batch. The shell calls it for every batch of the project. */
export function foldLiveBatch({ turnId, number, events }: LiveBatch): void {
  const held = runs.get(turnId) ?? { next: 0, cut: false, text: "" };
  const ends = events.some((e) => e.type === "RUN_FINISHED" || e.type === "RUN_ERROR");
  if (held.cut || number !== held.next) {
    if (!held.cut) logDebug(["frontend"], "the live text of a turn has a gap", { turnId, number, expected: held.next });
    put(turnId, ends ? null : { next: 0, cut: true, text: "" });
    return;
  }
  put(turnId, ends ? null : { next: number + 1, cut: false, text: events.reduce(textAfter, held.text) });
}

/** A change of the project, and the start of a test. */
export function clearLiveText(): void {
  for (const turnId of [...runs.keys()]) put(turnId, null);
}

/** The text that the turn shows now, or an empty text. */
export function useLiveText(turnId: string): string {
  const read = () => runs.get(turnId)?.text ?? "";
  return useSyncExternalStore((listener) => {
    const of = listeners.get(turnId) ?? new Set();
    of.add(listener);
    listeners.set(turnId, of);
    return () => {
      of.delete(listener);
      if (of.size === 0) listeners.delete(turnId);
    };
  }, read);
}
