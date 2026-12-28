/**
 * What the active tab shows, as the subject of the next message of the small
 * window of the agent (`GPR-gerald-presence.md` GPR-FR-AAVO). Null for a tab
 * that shows no document, task, change, or Factory thing.
 */
import type { MessageSubject } from "../../state/messageSubject";
import type { SideThing } from "../../state/dashboardView";
import type { FactorySelection, FactoryTabTarget, Tab } from "../../types";

/** FDS-FR-NGPJ: what the turn receives as the selection of a thing of the Factory. */
export function selectionOf(target: SideThing | FactoryTabTarget | undefined): FactorySelection | undefined {
  switch (target?.kind) {
    case "change_request":
    case "merge":
    case "milestone":
      return { itemId: target.itemId };
    case "plan_feature":
      return { featureId: target.itemId };
    // A feature of a proposal row has no item yet.
    case "feature":
      return "itemId" in target ? { featureId: target.itemId } : undefined;
    case "run":
      return { runId: target.runId };
    default:
      return undefined;
  }
}

export function subjectOfTab(tab: Tab | undefined): MessageSubject | null {
  if (!tab) return null;
  if (tab.factory) return { label: tab.label, selection: selectionOf(tab.factory) };
  if (tab.artifactId && !tab.streamId) return { label: tab.label, quote: { text: "", from: `About ${tab.artifactId}` } };
  if (tab.draftId) return { label: tab.label, quote: { text: "", from: `About the task ${tab.label}` } };
  if (tab.openspecChange) return { label: tab.label, quote: { text: "", from: `About the OpenSpec change ${tab.openspecChange.name}` } };
  return null;
}
