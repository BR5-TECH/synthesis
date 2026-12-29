/** What the page says where it asks nothing (`DRV-drift-review.md` DRV-FR-ZFRP to DRV-FR-TJEM). Pure. */
import type { DriftView } from "../../state/driftChecks";
import { openIn, openTotal, placesOf } from "../../state/driftRules";
import type { DriftCheck } from "../../types";
import { count, partsWords, STEP_NAMES } from "./words";

export interface DriftEnd {
  title: string;
  lead: string;
  /** **Plan the work** is the act of this end. */
  plans?: boolean;
}

export function endOf(check: DriftCheck, view: Pick<DriftView, "step" | "isChosen" | "planning" | "later">, agent: string, isBesideTalk: boolean): DriftEnd {
  const { summary, differences } = check;
  const { step, planning } = view;
  const open = openTotal(check);
  // DRV-FR-PFOO: the author opened a step where nothing is open.
  if (view.isChosen && step && openIn(check, step).length === 0 && open > 0) {
    return { title: "Nothing is open here", lead: `You decided each difference of ${STEP_NAMES[step]}.` };
  }
  const work = differences.filter((d) => d.state === "to_plan" || d.state === "planned").length;
  if (planning === "sending" || planning === "asked") {
    const where = isBesideTalk ? "The proposal opens here." : "The proposal comes in the conversation of the Dashboard.";
    return { title: `${agent} plans the work`, lead: `${count(work, "thing")} ${work === 1 ? "is" : "are"} left to build. ${where}` };
  }
  if (summary.state === "waiting" || summary.state === "running") {
    return { title: "Nothing waits for you now", lead: "The check goes on. New differences come here." };
  }
  if (open > 0) {
    return { title: `You left ${open} for later`, lead: open === 1 ? "It stays here, and in what waits for you. Open its step to decide it." : "They stay here, and in what waits for you. Open a step to decide them." };
  }
  if (planning === "failed") {
    return { title: "The work has no plan yet", lead: `${agent} made no proposal from it. Try again, or say in the conversation what you want.`, plans: true };
  }
  // Only the author starts the plan, so that the last answer can still be taken back.
  if (summary.toPlan > 0) {
    const places = placesOf(check);
    const left = `${count(summary.toPlan, "thing")} ${summary.toPlan === 1 ? "is" : "are"} left to build.`;
    return { title: "Everything is decided", lead: places > 0 ? `The HLD is updated in ${count(places, "place")}, and ${left}` : left, plans: true };
  }
  if (summary.parts.total > 0 && check.parts.every((part) => part.state === "waiting" || part.state === "not_checked")) {
    return { title: "The check compared nothing", lead: "" };
  }
  if (summary.parts.total === 0) return { title: "The check compared nothing", lead: "It ended before the agent divided the work into parts." };
  const planned = differences.filter((d) => d.state === "planned").length;
  return {
    title: `The HLD is true ${differences.length > 0 ? "again " : ""}for what was checked`,
    lead: `${planned > 0 ? `${count(planned, "thing")} to build ${planned === 1 ? "is" : "are"} in the proposal of ${agent}. ` : ""}${summary.parts.left > 0 ? "" : partsWords(summary)}`,
  };
}
