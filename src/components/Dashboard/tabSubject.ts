/**
 * What the active tab shows, as the subject of the next message of the small
 * window of the agent (`GPR-gerald-presence.md` GPR-FR-AAVO). Null for a tab
 * that shows no document, draft, change, or Factory thing.
 */
import type { MessageSubject } from "../../state/messageSubject";
import type { FactorySelection, Tab } from "../../types";

/** FDS-FR-NGPJ: what the turn receives as the selection of a Factory tab. */
function selectionOf(tab: Tab): FactorySelection | undefined {
  const target = tab.factory;
  switch (target?.kind) {
    case "change_request":
    case "merge":
      return { itemId: target.itemId };
    case "plan_feature":
      return { featureId: target.itemId };
    case "run":
      return { runId: target.runId };
    default:
      return undefined;
  }
}

export function subjectOfTab(tab: Tab | undefined): MessageSubject | null {
  if (!tab) return null;
  if (tab.factory) return { label: tab.label, selection: selectionOf(tab) };
  if (tab.artifactId && !tab.streamId) return { label: tab.label, quote: { text: "", from: `About ${tab.artifactId}` } };
  if (tab.draftId) return { label: tab.label, quote: { text: "", from: `About the draft ${tab.label}` } };
  if (tab.openspecChange) return { label: tab.label, quote: { text: "", from: `About the change ${tab.openspecChange.name}` } };
  return null;
}
