/**
 * Open a thing of a card in its tab, for a surface that has no side
 * (`DDS-task-discussion.md` DDS-FR-DKNF, `GPR-gerald-presence.md` GPR-FR-GEPV).
 */
import { requestDashboardAttention, requestDashboardThing } from "../../state/dashboardRequests";
import { showDrift } from "../../state/driftRoutes";
import { artifactReviewKey, revealHunk } from "../../state/taskDiscussion";
import type { SideThing } from "../../state/dashboardView";
import { requestProjectView } from "../../state/editorViews";
import { openFactoryTab, openProjectFile, routeFactoryFromTab } from "../../state/factoryTabs";
import { tabOf } from "./side/Side";

export function openThing(thing: SideThing): void {
  if (thing.kind === "document") {
    // DDS-FR-OUBJ: a document that opens from the conversation shows the conversation.
    requestProjectView(thing.path);
    openProjectFile(thing.path);
    if (thing.hunkId) revealHunk(artifactReviewKey(thing.path), thing.hunkId);
    return;
  }
  if (thing.kind === "milestone") {
    routeFactoryFromTab({ kind: "plan_item", itemId: thing.itemId });
    return;
  }
  if (thing.kind === "waits") {
    requestDashboardAttention(true);
    return;
  }
  if (thing.kind === "proposal" || thing.kind === "follow_up" || thing.kind === "queue" || thing.kind === "features") {
    requestDashboardThing(thing);
    return;
  }
  if (thing.kind === "drift") {
    showDrift(thing.checkId);
    return;
  }
  const tab = tabOf(thing);
  if (tab) openFactoryTab(tab);
}
