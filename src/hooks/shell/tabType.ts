import type { Dispatch, SetStateAction } from "react";

import * as api from "../../api";
import { typeChip } from "../../artifactTypes";
import { logDebug, logWarn } from "../../logging";
import type { Tab } from "../../types";

/**
 * TAB-FR-SZGD / PST-FR-QQAE: read the resolved type of the file at `path` and
 * set it, and its chip, on the tab `tabId`. A tab that has a type by then
 * keeps it. A failed read leaves the tab with no type.
 */
export function resolveTabType(setTabs: Dispatch<SetStateAction<Tab[]>>, tabId: string, path: string): void {
  void api
    .openArtifactById(path)
    .then((opened) => {
      if (!opened) return;
      const type = opened.artifactType;
      logDebug(["frontend"], "tab type resolved", { type: type ?? "none", rule: "TAB-FR-SZGD" });
      if (!type) return;
      setTabs((ts) =>
        ts.map((t) => (t.id === tabId && t.type === undefined ? { ...t, type, chip: t.chip ?? typeChip(type) } : t)),
      );
    })
    .catch((e) => {
      logWarn(["frontend"], "tab type could not be resolved", { error: e instanceof Error ? e.message : String(e) });
    });
}
