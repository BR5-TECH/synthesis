/**
 * The delegation records of one discussion (`DLC-delegation-card.md`
 * DLC-FR-MQMI): read when the surface mounts, then kept up to date from the
 * change event.
 */
import { useEffect, useMemo, useState } from "react";

import { listDelegations, onDelegationChanged } from "../api/delegation";
import { logWarn } from "../logging";
import type { Delegation } from "../types";

export function useDelegations(discussionId: string): readonly Delegation[] {
  const [records, setRecords] = useState<ReadonlyMap<string, Delegation>>(new Map());

  useEffect(() => {
    let live = true;
    /** The records that an event gave: newer than what the list answers. */
    const changed = new Set<string>();
    const listening = onDelegationChanged((record) => {
      if (!live || record.discussionId !== discussionId) return;
      changed.add(record.id);
      setRecords((held) => new Map(held).set(record.id, record));
    });
    // Listen first, then list, so no change falls between the two.
    void listening
      .then(() => listDelegations(discussionId))
      .then((listed) => {
        if (!live) return;
        setRecords((held) => {
          const next = new Map(held);
          for (const record of listed ?? []) {
            if (!changed.has(record.id)) next.set(record.id, record);
          }
          return next;
        });
      })
      .catch((error) => {
        logWarn(["frontend"], "the delegation records could not be read", {
          discussionId,
          error: String(error),
        });
      });
    return () => {
      live = false;
      void listening.then((stop) => stop()).catch(() => {});
    };
  }, [discussionId]);

  return useMemo(
    () =>
      [...records.values()]
        .filter((record) => record.discussionId === discussionId)
        .sort((a, b) => a.createdAt.localeCompare(b.createdAt) || a.id.localeCompare(b.id)),
    [records, discussionId],
  );
}
