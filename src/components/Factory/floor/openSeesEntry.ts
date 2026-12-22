/**
 * FFL-FR-FKUE: a Sees chip that names an item, a run, or an HLD feature opens
 * it. The routes are those of each other Factory surface (`routeFactory`).
 */
import * as api from "../../../api";
import { logDebug, logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { openHldFile, routeFactoryFromTab } from "../../../state/factoryTabs";
import type { FactorySeesEntry } from "../../../types";

/** FOR-FR-VSBY: the id of an ad-hoc item. It names no plan item. */
const ADHOC_ID = /^AH-\d+$/;

/**
 * FFL-FR-PLMV: the chip `AH-<n>` opens the merge decision tab of the item
 * where it waits for its pull request, and else the run tab of its latest run.
 * An item with no run opens nothing.
 */
async function openAdhocItem(itemId: string): Promise<void> {
  try {
    const item = (await api.getFactoryState()).items.find((i) => i.itemId === itemId);
    const runId = item?.runs[item.runs.length - 1] ?? null;
    if (!item) return;
    if (item.status === "awaiting_merge") routeFactoryFromTab({ kind: "merge", itemId, runId });
    else if (runId) routeFactoryFromTab({ kind: "run", runId, view: "run" });
  } catch (e) {
    logWarn(["frontend"], "factory sees chip not opened", { kind: "item", code: factoryErrorCode(e) });
  }
}

export async function openSeesEntry(entry: FactorySeesEntry): Promise<void> {
  const ref = entry.ref;
  if (!ref) return;
  logDebug(["frontend"], "factory sees chip opened", { kind: entry.kind });
  switch (entry.kind) {
    case "run":
      routeFactoryFromTab({ kind: "run", runId: ref, view: "run" });
      return;
    case "item":
      if (ADHOC_ID.test(ref)) {
        await openAdhocItem(ref);
        return;
      }
      routeFactoryFromTab({ kind: "plan_item", itemId: ref });
      return;
    case "feature":
      routeFactoryFromTab({ kind: "plan_feature", itemId: ref });
      return;
    case "hld":
      try {
        // HLE-FR-MKCV: the HLD file of the feature, with the feature selected.
        const index = await api.loadHldIndex();
        const file = index.files.find((f) => !f.missing && f.features.some((x) => x.id === ref));
        if (file) openHldFile(file.path, { featureId: ref });
      } catch (e) {
        logWarn(["frontend"], "factory sees chip not opened", { kind: entry.kind, code: factoryErrorCode(e) });
      }
      return;
  }
}
