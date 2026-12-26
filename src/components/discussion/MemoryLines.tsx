/**
 * The memory lines of a discussion (`MMU-memory-ui.md` MMU-FR-AXXS to
 * MMU-FR-PSDP): one quiet line for each thing that the default agent saved,
 * changed, or removed, below the comment of that turn.
 */
import { useMemo, useRef, useState, type ReactNode } from "react";

import { openSettingsWindow } from "../../api";
import { memoryErrorMessage, undoAgentMemoryChange } from "../../api/memory";
import { useMemoryEvents } from "../../hooks/useMemoryEvents";
import { logInfo, logWarn } from "../../logging";
import { formatSectionAddress } from "../../settingsWindow";
import type { Comment, MemoryEvent } from "../../types";

/** MMU-FR-AXXS. A `confirmed` event has no line (MMU-FR-TYAA). */
const WORDS: Partial<Record<MemoryEvent["change"], string>> = {
  added: "Remembered",
  revised: "Updated",
  superseded: "Replaced",
  retired: "Forgot",
  erased: "Erased from memory",
};

/**
 * MMU-FR-AXXS: the index of the comment that each line follows. A turn changes
 * memory before it posts, so its comment is the first one that is not older
 * than the event. A review has no comment after it, and stands last.
 */
export function placeEvents(
  comments: readonly Pick<Comment, "createdAt">[],
  events: readonly MemoryEvent[],
): ReadonlyMap<number, MemoryEvent[]> {
  const placed = new Map<number, MemoryEvent[]>();
  for (const event of events) {
    if (!WORDS[event.change]) continue;
    const at = Date.parse(event.at);
    const found = comments.findIndex((c) => Date.parse(c.createdAt) >= at);
    const index = found < 0 ? comments.length - 1 : found;
    placed.set(index, [...(placed.get(index) ?? []), event]);
  }
  return placed;
}

function MemoryLine({
  event,
  error,
  onUndo,
}: {
  event: MemoryEvent;
  /** Why the last undo was refused. */
  error: string | undefined;
  onUndo: () => void;
}) {
  const line = useRef<HTMLDivElement>(null);
  const open = () => {
    const group = event.scope === "author" ? "global" : "project";
    openSettingsWindow(formatSectionAddress(group, "memory", event.entryId)).catch((error) =>
      logWarn(["frontend"], "Settings window could not be opened", { error: String(error) }),
    );
  };
  return (
    <div
      ref={line}
      className="memory-line"
      tabIndex={-1}
      data-testid="memory-line"
      data-change={event.change}
    >
      <span>
        {event.undone ? "Undone" : WORDS[event.change]}
        {event.title && ": "}
      </span>
      {event.title && (
        <button type="button" className="memory-line__title" onClick={open}>
          {event.title}
        </button>
      )}
      {event.undoable && (
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          aria-label={`Undo: ${WORDS[event.change]} ${event.title}`}
          onClick={() => {
            // The action goes away with the answer, and the line stays.
            line.current?.focus();
            onUndo();
          }}
        >
          Undo
        </button>
      )}
      {error && (
        <span className="memory-line__error" role="alert">
          {error}
        </span>
      )}
    </div>
  );
}

/** The lines of one discussion, by the comment that each one follows. */
export function useMemoryLines(discussionId: string, comments: readonly Comment[]) {
  const { events, read } = useMemoryEvents(discussionId);
  const [refused, setRefused] = useState<ReadonlyMap<string, string>>(new Map());
  const placed = useMemo(() => placeEvents(comments, events), [comments, events]);

  const undo = (event: MemoryEvent) => {
    undoAgentMemoryChange(event.id)
      .then(() => {
        read();
        logInfo(["frontend"], "a memory change was undone", { eventId: event.id });
      })
      .catch((error) =>
        setRefused((held) => new Map(held).set(event.id, memoryErrorMessage(error))),
      );
  };

  /** The lines that follow the comment at `index`. */
  const after = (index: number): ReactNode => {
    const here = placed.get(index);
    return here ? (
      <div className="memory-lines">
        {here.map((event) => (
          <MemoryLine
            key={event.id}
            event={event}
            error={refused.get(event.id)}
            onUndo={() => undo(event)}
          />
        ))}
      </div>
    ) : null;
  };
  return { after };
}
