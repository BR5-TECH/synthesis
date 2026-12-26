/**
 * The memory events of one discussion (`MMU-memory-ui.md` MMU-FR-GPZU): read
 * when the surface mounts, and again when the memory changes for it.
 */
import { useEffect, useState } from "react";

import { listAgentMemoryEvents, onAgentMemoryChanged } from "../api/memory";
import { logDebug } from "../logging";
import type { MemoryEvent } from "../types";

const NONE: readonly MemoryEvent[] = [];

export function useMemoryEvents(discussionId: string): readonly MemoryEvent[] {
  const [held, setHeld] = useState<{ of: string; events: readonly MemoryEvent[] }>({
    of: discussionId,
    events: NONE,
  });

  useEffect(() => {
    let live = true;
    /** The newest read wins, whichever answers last. */
    let latest = 0;
    const read = () => {
      const own = ++latest;
      listAgentMemoryEvents(discussionId)
        .then((events) => {
          if (live && own === latest) setHeld({ of: discussionId, events: events ?? NONE });
        })
        .catch((error) => {
          logDebug(["frontend"], "the memory events of a discussion could not be read", {
            discussionId,
            error: String(error),
          });
        });
    };
    // Listen first, then read, so no change falls between the two.
    const listening = onAgentMemoryChanged((change) => {
      // A change of the author in Settings can touch an entry of this
      // discussion, so its undo can be gone.
      if (change.discussionId === null || change.discussionId === discussionId) read();
    });
    listening.catch(() => undefined).then(() => {
      if (live) read();
    });
    return () => {
      live = false;
      void listening.then((stop) => stop()).catch(() => undefined);
    };
  }, [discussionId]);

  return held.of === discussionId ? held.events : NONE;
}
