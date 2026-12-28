import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { coalescedRun } from "../../coalescedRun";
import { onChangesUpdated } from "../../events";
import { logWarn } from "../../logging";
import type { EntityVersions } from "../../types";
import { historyErrorText } from "./words";

export interface VersionsRead {
  list: EntityVersions | null;
  error: string | null;
  reload: () => void;
}

/**
 * HVW-FR-JMZC: the versions of one artifact, read again when the change set or
 * the branch moves. The present list stays until the new one arrives. An answer
 * for an artifact that the panel left is dropped.
 */
export function useVersions(entityId: string | null): VersionsRead {
  const [read, setRead] = useState<{
    id: string | null;
    list: EntityVersions | null;
    error: string | null;
  }>({ id: null, list: null, error: null });
  const wanted = useRef(entityId);
  wanted.current = entityId;

  const load = useCallback(async () => {
    if (entityId === null) return;
    try {
      const list = await api.listVersionsForEntity(entityId);
      if (wanted.current === entityId) setRead({ id: entityId, list, error: null });
    } catch (e) {
      logWarn(["frontend"], "versions not read", { rule: "HVW-FR-QWNB" });
      if (wanted.current === entityId)
        setRead({ id: entityId, list: null, error: historyErrorText(e) });
    }
  }, [entityId]);

  const runner = useRef<{ run: () => void } | null>(null);
  useEffect(() => {
    const own = coalescedRun(load);
    runner.current = own;
    own.run();
    let unlisten: (() => void) | undefined;
    let gone = false;
    void onChangesUpdated(() => own.run()).then((fn) => {
      if (gone) fn();
      else unlisten = fn;
    });
    return () => {
      gone = true;
      own.dispose();
      unlisten?.();
    };
  }, [load]);
  const reload = useCallback(() => runner.current?.run(), []);

  const current = read.id === entityId;
  return { list: current ? read.list : null, error: current ? read.error : null, reload };
}
