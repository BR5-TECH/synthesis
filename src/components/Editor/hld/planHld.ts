/**
 * **Plan this** from an HLD file (`HLE-hld-editor.md` HLE-FR-TVLF,
 * HLE-FR-HQYT, HLE-FR-VAGT, HLE-FR-HBNC): save the file, and post the request
 * to the discussion that plans it.
 */
import { logWarn } from "../../../logging";
import type { EditSessionStore } from "../../../state/editSessions";
import type { FactoryPlan } from "../../../state/factoryPlan";
import { planFeature, planThis } from "../../../state/planThis";
import type { FactoryState } from "../../../types";

/** HLE-FR-HQYT: the one open feature of the plan among `linked`, or null. */
export function openPlanFeature(
  plan: FactoryPlan | null,
  state: FactoryState | null,
  linked: readonly string[],
): { id: string; name: string } | null {
  const open = (state?.items ?? []).filter(
    (i) => i.kind === "feature" && linked.includes(i.itemId) && i.status !== "merged" && i.status !== "dropped",
  );
  if (open.length !== 1) return null;
  const { itemId } = open[0];
  return { id: itemId, name: plan?.byId.get(itemId)?.name ?? itemId };
}

export async function planHld(input: {
  path: string;
  /** The name of the part, or null for text in no part. */
  part: string | null;
  /** The selected text, or empty. */
  text: string;
  /** The plan items that link the part. */
  linked: readonly string[];
  sessions: EditSessionStore;
  plan: FactoryPlan | null;
  state: FactoryState | null;
}): Promise<boolean> {
  const { path, part, text, linked, sessions, plan, state } = input;
  // HLE-FR-HBNC: the agent reads the file from the disk.
  const saved = await sessions.flush(path);
  if (!saved.ok) {
    logWarn(["frontend"], "plan this stopped: the hld file is not saved", { reason: saved.blocked ?? "" });
    return false;
  }
  const planned = part === null ? null : openPlanFeature(plan, state, linked);
  if (planned) {
    planFeature(planned.id, planned.name, text, `It delivers the HLD part "${part}" of ${path}.`);
    return true;
  }
  return planThis({ kind: "hld", path, part, text });
}
