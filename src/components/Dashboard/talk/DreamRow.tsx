/**
 * A dream of the default agent (`MMU-memory-ui.md` MMU-FR-EFSO, `DSH-dashboard.md`
 * DSH-FR-IMDF): one quiet row in the conversation, which opens the list of its changes.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import { listAgentDreams, memoryErrorMessage, onAgentDreamEnded, onAgentMemoryChanged, undoAgentMemoryChange } from "../../../api/memory";
import { logDebug, logInfo } from "../../../logging";
import type { AgentDream, MemoryEvent } from "../../../types";
import { Icon } from "../../icons";
import { clockOf } from "../cards/CardParts";

/** How many dreams the page reads. The older ones are in the memory of the Settings. */
const DREAMS = 30;

/** The word of a change, or null for one that has no row: a new entry shows for what it replaced. */
function wordOf(change: MemoryEvent): string | null {
  switch (change.change) {
    case "added":
      return change.merged ? "Merged" : change.kind === "practice" ? "New practice" : "Added";
    case "retired":
      return change.kind === "practice" ? "Dropped" : "Forgot";
    case "revised":
      return "Updated";
    default:
      return null;
  }
}

const COUNTED: [string, (n: number) => string][] = [
  ["Added", (n) => `${n} added`],
  ["Merged", (n) => `${n} merged`],
  ["Updated", (n) => `${n} updated`],
  ["New practice", (n) => `${n} new ${n === 1 ? "practice" : "practices"}`],
  ["Dropped", (n) => `${n} ${n === 1 ? "practice" : "practices"} dropped`],
  ["Forgot", (n) => `${n} forgotten`],
];

/** The changes that have a row. */
export const shownChanges = (dream: AgentDream): MemoryEvent[] => dream.changes.filter((change) => wordOf(change) !== null);

/** `2 added, 1 merged, 1 new practice`. A change that was taken back does not count. */
export function dreamWords(dream: AgentDream): string {
  const words = dream.changes.filter((change) => !change.undone).map(wordOf);
  const parts = COUNTED.flatMap(([word, of]) => {
    const count = words.filter((w) => w === word).length;
    return count > 0 ? [of(count)] : [];
  });
  return parts.join(", ") || "all changes undone";
}

export function useDreams(on: boolean): { dreams: readonly AgentDream[]; read: () => void } {
  const [dreams, setDreams] = useState<readonly AgentDream[]>([]);
  const live = useRef(true);
  const read = useCallback(() => {
    listAgentDreams(DREAMS).then(
      (list) => live.current && setDreams((list ?? []).filter((dream) => shownChanges(dream).length > 0)),
      // Memory that is off or not available has no row.
      (error: unknown) => logDebug(["frontend"], "the dreams could not be read", { error: String(error) }),
    );
  }, []);
  useEffect(() => {
    if (!on) return;
    live.current = true;
    read();
    const pending = [onAgentDreamEnded(read), onAgentMemoryChanged(read)];
    return () => {
      live.current = false;
      pending.forEach((p) => void p.then((stop) => stop()).catch(() => {}));
    };
  }, [on, read]);
  return { dreams, read };
}

export function DreamRow({ dream, agent, onUndone }: { dream: AgentDream; agent: string; onUndone: () => void }) {
  const [open, setOpen] = useState(false);
  const [refused, setRefused] = useState<Record<string, string>>({});
  const list = useRef<HTMLUListElement>(null);
  const undo = (change: MemoryEvent) => {
    // The action goes away with the answer, and the list stays.
    list.current?.focus();
    undoAgentMemoryChange(change).then(
      () => {
        logInfo(["frontend"], "a memory change was undone", { eventId: change.id });
        onUndone();
      },
      (error) => setRefused((held) => ({ ...held, [change.id]: memoryErrorMessage(error) })),
    );
  };
  return (
    <div className="dash-dream" data-testid="dream">
      <button type="button" className="dash-dream__line" aria-expanded={open} onClick={() => setOpen((now) => !now)}>
        <Icon.Caret size={12} aria-hidden="true" />
        <span>
          {agent} went over the memory: {dreamWords(dream)}
        </span>
        <span className="dds-stream__time">{clockOf(dream.endedAt)}</span>
      </button>
      {open && (
        <ul ref={list} tabIndex={-1} aria-label="What changed in the memory">
          {shownChanges(dream).map((change) => (
            <li key={change.id}>
              <span className="dash-dream__word">{change.undone ? "Undone" : wordOf(change)}</span>
              <span className="dash-dream__text">
                <span>{change.title}</span>
                {change.reason && <span className="dash-dream__reason">{change.reason}</span>}
                {refused[change.id] && <span role="alert">{refused[change.id]}</span>}
              </span>
              {change.undoable && (
                <button type="button" className="btn btn--ghost btn--sm" aria-label={`Undo: ${wordOf(change)} ${change.title}`} onClick={() => undo(change)}>
                  Undo
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
