/**
 * **Plan this** from an HLD file (`HLE-hld-editor.md` HLE-FR-TVLF,
 * HLE-FR-HQYT, HLE-FR-KWVJ, HLE-FR-HBNC): save the file, give the new feature
 * its ID, and post the request to the discussion that plans it.
 */
import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import type { EditSessionStore } from "../../../state/editSessions";
import type { FactoryPlan } from "../../../state/factoryPlan";
import { showFactoryRefusal } from "../../../state/factoryToasts";
import { planFeature, planThis } from "../../../state/planThis";
import type { FactoryState } from "../../../types";
import { runMainBranchWrite, WRITE_CANCELLED } from "../../../state/mainBranchWrite";
import { asWriteRefusal, originalRefusal } from "../../Factory/tabs/mergeFlow";
import { titledLineAt } from "./hldModel";

/** The text that the author wants to plan. */
export interface HldPlanText {
  /** The HLD feature that holds the text, or null. */
  featureId: string | null;
  text: string;
  /** Where the text stands in the saved source, or null where it is not known. */
  offsetIn: (source: string) => number | null;
}

/** HLE-FR-HQYT: the one open feature of the plan that cites `featureId`, or null. */
export function openPlanFeature(plan: FactoryPlan | null, state: FactoryState | null, featureId: string): { id: string; name: string } | null {
  const open = (state?.items ?? []).filter(
    (i) => i.kind === "feature" && i.hld.includes(featureId) && i.status !== "merged" && i.status !== "dropped",
  );
  if (open.length !== 1) return null;
  const { itemId } = open[0];
  return { id: itemId, name: plan?.byId.get(itemId)?.name ?? itemId };
}

export async function planHld(input: {
  path: string;
  about: HldPlanText;
  ids: ReadonlySet<string>;
  sessions: EditSessionStore;
  plan: FactoryPlan | null;
  state: FactoryState | null;
}): Promise<boolean> {
  const { path, about, ids, sessions, plan, state } = input;
  // HLE-FR-HBNC: the agent reads the file from the disk.
  const saved = await sessions.flush(path);
  if (!saved.ok) {
    logWarn(["frontend"], "plan this stopped: the hld file is not saved", { reason: saved.blocked ?? "" });
    return false;
  }
  let featureId = about.featureId;
  if (featureId === null) {
    const source = sessions.get(path)?.buffer ?? "";
    const offset = about.offsetIn(source);
    const titled = offset === null ? null : titledLineAt(source, offset, ids);
    if (titled) {
      try {
        const { line, title } = titled;
        const assign = () => api.assignHldFeatureId(path, line, title).catch((e: unknown) => Promise.reject(asWriteRefusal(e)));
        // MBW-FR-RMCO: the ID is a write to the HLD file on the active branch.
        const assigned = await runMainBranchWrite("edit_file", assign);
        if (assigned === WRITE_CANCELLED) return false;
        featureId = assigned.id;
      } catch (error) {
        showFactoryRefusal("The feature got no ID", originalRefusal(error));
        return false;
      }
      // The core wrote the ID to the file. The open tab takes it. Where the
      // author typed meanwhile, the tab asks what to keep, as for each other
      // change on the disk (EXC-FR-VTUH).
      if (!sessions.get(path)?.dirty) await sessions.reload(path);
      logInfo(["frontend"], "plan this gave a feature its id", { id: featureId });
    }
  }
  const planned = featureId === null ? null : openPlanFeature(plan, state, featureId);
  if (planned) {
    planFeature(planned.id, planned.name, about.text);
    return true;
  }
  return planThis({ kind: "hld", path, featureId, text: about.text });
}
