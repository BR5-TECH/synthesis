/**
 * The memory events of one discussion (`MMU-memory-ui.md` MMU-FR-GPZU): read
 * when the surface mounts, and again when the memory changes for it.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import { listAgentMemoryEvents, onAgentMemoryChanged } from "../api/memory";
import { logDebug } from "../logging";
import type { MemoryEvent } from "../types";

const NONE: readonly MemoryEvent[] = [];

export function useMemoryEvents(discussionId: string): {
  events: readonly MemoryEvent[];
  read: () => void;
} {
  const [held, setHeld] = useState<{ of: string; events: readonly MemoryEvent[] }>({
    of: discussionId,
    events: NONE,
  });
  /** The newest read wins, whichever answers last. An unmount ends them all. */
  const latest = useRef(0);

  const read = useCallback(() => {
    const own = ++latest.current;
    listAgentMemoryEvents(discussionId)
      .then((events) => {
        if (own === latest.current) setHeld({ of: discussionId, events: events ?? NONE });
      })
      .catch((error) => {
        logDebug(["frontend"], "the memory events of a discussion could not be read", {
          discussionId,
          error: String(error),
        });
      });
  }, [discussionId]);

  useEffect(() => {
    let live = true;
    // Listen first, then read, so no change falls between the two.
    const listening = onAgentMemoryChanged((change) => {
      // A change of the author in Settings can touch an entry of this
      // discussion, so its undo can be gone.
      if (live && (change.discussionId === null || change.discussionId === discussionId)) read();
    });
    void listening
      .catch(() => undefined)
      .then(() => {
        if (live) read();
      });
    return () => {
      live = false;
      latest.current += 1;
      void listening.then((stop) => stop()).catch(() => undefined);
    };
  }, [discussionId, read]);

  return { events: held.of === discussionId ? held.events : NONE, read };
}
