import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { logWarn } from "../logging";
import { AI_ERRORS, type ModelImageCheck } from "../types";

/**
 * AII-FR-RYPC / AII-FR-NHZD: the open project's image checks of the Custom
 * provider. Read when the Custom tab opens and again after each verification.
 * A `no_project_open` refusal is what tells the row that no project is open.
 */
export function useAiImageChecks(active: boolean) {
  const [checks, setChecks] = useState<ModelImageCheck[]>([]);
  const [projectOpen, setProjectOpen] = useState(true);
  /** Only the newest read may set the state, so a slow older read is dropped. */
  const latest = useRef(0);

  const reload = useCallback(async () => {
    const read = ++latest.current;
    try {
      const list = await api.listAiApiModelImageChecks("custom");
      if (read !== latest.current) return;
      setProjectOpen(true);
      setChecks(Array.isArray(list) ? list : []);
    } catch (e) {
      if (read !== latest.current) return;
      const noProject = String(e) === AI_ERRORS.noProjectOpen;
      setProjectOpen(!noProject);
      setChecks([]);
      if (!noProject) {
        logWarn(["frontend", "ai"], "ai api image checks not read", { error: String(e) });
      }
    }
  }, []);

  useEffect(() => {
    if (active) void reload();
  }, [active, reload]);

  /**
   * Put a result the backend returned in place of the earlier one. A list read
   * that started before it is older than it, so that read is dropped.
   */
  const put = useCallback((check: ModelImageCheck) => {
    latest.current++;
    setChecks((prev) => [
      ...prev.filter((c) => !(c.modelId === check.modelId && c.baseUrl === check.baseUrl)),
      check,
    ]);
  }, []);

  return { checks, projectOpen, reload, put };
}
