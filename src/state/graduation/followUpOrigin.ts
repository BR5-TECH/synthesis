/**
 * The Factory item of the run that proposed a follow-up
 * (`RNF-run-notes-and-follow-ups.md` RNF-FR-GWOJ, RNF-FR-MBVE).
 */
import type { FactoryItem, FactoryState } from "../../types";
import { featureOf, type FactoryPlan } from "../factoryPlan";

/** The statuses after which nothing waits for an item. */
const ENDED: ReadonlySet<FactoryItem["status"]> = new Set(["merged", "dropped"]);

/** The Factory item of a run whose plan item stands under a feature, or null. */
export function originOf(runId: string, state: FactoryState | null, plan: FactoryPlan | null): FactoryItem | null {
  const item = state?.items.find((i) => i.runs.includes(runId)) ?? null;
  return item && plan && featureOf(plan, item.itemId) !== null ? item : null;
}

/** RNF-FR-MBVE: the item that a follow-up of `origin` waits for, or null. */
export const waitsForOrigin = (origin: FactoryItem | null): FactoryItem | null => (origin && !ENDED.has(origin.status) ? origin : null);
