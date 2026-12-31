/**
 * The text of each answer that a model writes now (`LVT-live-text.md`,
 * `CTA-comment-agent-turns.md` CTA-FR-YSNS). It is a preview: the stored comment
 * replaces it, and nothing here is kept, quoted, or spoken.
 */
import { useSyncExternalStore } from "react";

import { logDebug } from "../logging";
import type { LiveBatch } from "../types";

/** What the preview of one turn shows. */
interface Shown {
  text: string;
  /** LVT-FR-CYTT: only a turn of a remote agent has these two. */
  reasoning: string;
  activity: string;
}

interface Live extends Shown {
  /** LVT-FR-STNQ: the number that the next batch must have. */
  next: number;
  /** A batch is missing, so the run shows no text any more. */
  cut: boolean;
}

const NOTHING: Shown = { text: "", reasoning: "", activity: "" };

const runs = new Map<string, Live>();
const listeners = new Map<string, Set<() => void>>();

function put(turnId: string, live: Live | null): void {
  const before = runs.get(turnId) ?? NOTHING;
  if (live) runs.set(turnId, live);
  else runs.delete(turnId);
  const after = live ?? NOTHING;
  const changed =
    after.text !== before.text || after.reasoning !== before.reasoning || after.activity !== before.activity;
  if (changed) listeners.get(turnId)?.forEach((listener) => listener());
}

/** The preview of a turn after one event of it. */
function shownAfter(shown: Shown, event: LiveBatch["events"][number]): Shown {
  switch (event.type) {
    case "TEXT_MESSAGE_START":
      return { ...shown, text: "" };
    case "TEXT_MESSAGE_CONTENT":
      return { ...shown, text: shown.text + event.delta };
    case "REASONING_MESSAGE_START":
      return { ...shown, reasoning: "" };
    case "REASONING_MESSAGE_CONTENT":
      return { ...shown, reasoning: shown.reasoning + event.delta };
    case "ACTIVITY_SNAPSHOT": {
      // The content is data of a remote agent.
      const text = (event.content as { text?: unknown } | null)?.text;
      if (event.activityType !== "remote-activity" || typeof text !== "string") return shown;
      return { ...shown, activity: text };
    }
    // LVT-FR-EBJJ: what the turn set aside goes. The snapshot holds no message.
    case "MESSAGES_SNAPSHOT":
      return NOTHING;
    default:
      return shown;
  }
}

/** Fold one batch. The shell calls it for every batch of the project. */
export function foldLiveBatch({ turnId, number, events }: LiveBatch): void {
  const held = runs.get(turnId) ?? { ...NOTHING, next: 0, cut: false };
  const ends = events.some((e) => e.type === "RUN_FINISHED" || e.type === "RUN_ERROR");
  if (held.cut || number !== held.next) {
    if (!held.cut) logDebug(["frontend"], "the live text of a turn has a gap", { turnId, number, expected: held.next });
    put(turnId, ends ? null : { ...NOTHING, next: 0, cut: true });
    return;
  }
  const { text, reasoning, activity } = events.reduce<Shown>(shownAfter, held);
  put(turnId, ends ? null : { text, reasoning, activity, next: number + 1, cut: false });
}

/** A change of the project, and the start of a test. */
export function clearLiveText(): void {
  for (const turnId of [...runs.keys()]) put(turnId, null);
}

/** One part of the preview of the turn, or an empty text. */
function usePart(turnId: string, part: keyof Shown): string {
  const read = () => runs.get(turnId)?.[part] ?? "";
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

/** The text that the turn shows now, or an empty text. */
export const useLiveText = (turnId: string): string => usePart(turnId, "text");

/** LVT-FR-CYTT: the reasoning that a remote agent sends. */
export const useLiveReasoning = (turnId: string): string => usePart(turnId, "reasoning");

/** LVT-FR-CYTT: the latest activity that a remote agent sends. */
export const useLiveActivity = (turnId: string): string => usePart(turnId, "activity");
