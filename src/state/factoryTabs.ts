/**
 * The routes of the Factory surfaces to the shell (`TAB-tabs.md` TAB-FR-RHHY,
 * `HLE-hld-editor.md` HLE-FR-ESMW, HLE-FR-MKCV, HLE-FR-RKBB,
 * `RMP-roadmap-proposal.md` RMP-FR-HRGM).
 *
 * The shell registers the routes once, on the terms of `decompositionRoutes.ts`:
 * the surfaces that open a Factory tab sit several layers below the tab strip.
 * This module also holds the requests that an HLD file takes when its Editor
 * tab opens: the Gaps filter and the feature to select.
 */
import { useSyncExternalStore } from "react";

import * as api from "../api";
import { logDebug, logInfo } from "../logging";
import type { FactoryDiscussionTarget, FactoryTabTarget } from "../types";
import { openBatchDecision, openGo } from "./batchDecision";
import { getDiscussionSession, setComposerBody } from "./discussionSession";
import { focusDiscussion, requestPendingFocus } from "./discussionFocus";
import { routeFactory, type FactoryRoute, type FactoryRouteTargets, type RunTabView } from "./factoryRoutes";
import { featureOf, loadFactoryPlan } from "./factoryPlan";
import { requestTabView } from "./factoryTabRequests";
import { openProposedGo } from "./mapPlan/packages";
import { requestQueueProposalFocus } from "./queueProposalFocus";
import { showFactoryRefusal } from "./factoryToasts";

/** What the shell gives the Factory surfaces. */
export interface FactoryShellRoutes extends FactoryRouteTargets {
  /** TAB-FR-RHHY: open the tab of a subject, or focus the one that shows it. */
  openTab: (target: FactoryTabTarget, label: string) => void;
  /** RMP-FR-KSLV: set the label of the open tab of a subject. */
  relabel: (target: FactoryTabTarget, label: string) => void;
  /** RMP-FR-DNBG: close the open tab of a subject, if any. */
  close: (target: FactoryTabTarget) => void;
  /** MGD-FR-LNQZ: show the Changes panel. */
  openChanges?: () => void;
}

let routes: FactoryShellRoutes | null = null;

/** Wire the routes to the running shell. Called once, as the shell mounts. */
export function configureFactoryShell(next: FactoryShellRoutes | null): void {
  routes = next;
}

/** TAB-FR-RHHY: the tab id of a subject. Each kind is identified by its subject alone. */
export function factoryTabId(target: FactoryTabTarget): string {
  switch (target.kind) {
    case "roadmap":
      return `factory:roadmap:${target.discussionId}`;
    case "feature":
      return `factory:feature:${target.discussionId}:${target.rowKey}`;
    case "plan_feature":
      return `factory:plan-feature:${target.itemId}`;
    case "change_request":
      return `factory:change-request:${target.itemId}`;
    case "run":
      return `factory:run:${target.runId}`;
    case "merge":
      return `factory:merge:${target.itemId}`;
    case "reconcile":
      return "factory:reconcile";
  }
}

/** The label a Factory tab starts with, before its surface names it better. */
export function factoryTabLabel(target: FactoryTabTarget): string {
  switch (target.kind) {
    case "roadmap":
      return "Roadmap proposal";
    case "feature":
    case "plan_feature":
      return "Feature";
    case "change_request":
      return "Change request";
    case "run":
      return "Run";
    case "merge":
      return "Merge";
    case "reconcile":
      return "Reconcile";
  }
}

/** TAB-FR-RHHY: open the Factory tab of a subject. */
export function openFactoryTab(target: FactoryTabTarget, label = factoryTabLabel(target)): void {
  if (!routes) return;
  logDebug(["frontend"], "factory tab opened", { kind: target.kind });
  routes.openTab(target, label);
}

/** RMP-FR-KSLV: the surface of a tab names it. */
export function relabelFactoryTab(target: FactoryTabTarget, label: string): void {
  routes?.relabel(target, label);
}

/** RMP-FR-DNBG: close the tab of a subject. */
export function closeFactoryTab(target: FactoryTabTarget): void {
  routes?.close(target);
}

/** RMP-FR-WOTA: open a project file in the Editor. */
export function openProjectFile(path: string): void {
  routes?.openFile(path);
}

/**
 * MGD-FR-LNQZ: show the Changes panel in its branch mode against `base`. The
 * other fields of the panel record stay as stored.
 */
export async function openBranchChanges(base: string): Promise<void> {
  try {
    const held = await api.loadChangesPanelState();
    await api.saveChangesPanelState({ ...held, mode: "branch", targetBranch: base });
    logDebug(["frontend"], "changes panel opened in branch mode", {});
  } catch {
    logDebug(["frontend"], "changes panel record not written", {});
  }
  routes?.openChanges?.();
}

/** The route of a Factory surface that is not on the Dashboard (HLE-FR-JAHM). */
export function routeFactoryFromTab(route: FactoryRoute): void {
  if (routes) routeFactory(route, { ...routes, ...factoryTabRoutes(routes.openFile) });
}

/**
 * HLE-FR-ESMW / RMP-FR-HRGM / RMP-FR-VHAE: the routes of `routeFactory` that
 * open a Factory surface. `openFile` is the way of the caller to open a file.
 */
export function factoryTabRoutes(
  openFile: (path: string) => void,
): Pick<
  FactoryRouteTargets,
  | "openHldFile"
  | "addPlanItem"
  | "openRoadmap"
  | "openPlanFeature"
  | "openChangeRequest"
  | "openRunTab"
  | "openBatch"
  | "openGo"
  | "openMerge"
  | "openReconcile"
  | "focusQueueProposal"
> {
  return {
    openHldFile: (path, gapFilter) => {
      if (gapFilter) recordHldRequest(path, { gapFilter });
      openFile(path);
    },
    // WQU-FR-HFMJ: the add flow of the Map Delivery lens, which the shell owns.
    addPlanItem: (milestoneId, kind) => {
      if (routes?.addPlanItem) routes.addPlanItem(milestoneId, kind);
      else routes?.showPlanItem(milestoneId);
    },
    openRoadmap: (itemId) => void openRoadmapProposal(itemId),
    openPlanFeature: (itemId) => openFactoryTab({ kind: "plan_feature", itemId }),
    openChangeRequest: (itemId) => void openChangeRequestTab(itemId),
    openRunTab: (runId, view, entry) => openRunTab(runId, view, entry),
    openBatch: (itemIds) => openBatchDecision(itemIds),
    openGo: (scope, name) => {
      if (scope.kind === "package") void openProposedGo(scope);
      else openGo({ scope, name });
    },
    openMerge: (itemId) => openFactoryTab({ kind: "merge", itemId }),
    openReconcile: () => openFactoryTab({ kind: "reconcile" }),
    focusQueueProposal: (proposalId) => requestQueueProposalFocus(proposalId),
  };
}

/**
 * CRA-FR-TSGD: open the change request tab of the feature of `itemId`, or
 * focus the open one, and select the change request of `itemId` where it is
 * a task. An item with no feature is its own subject.
 */
export async function openChangeRequestTab(itemId: string): Promise<void> {
  let subject = itemId;
  try {
    const plan = await loadFactoryPlan();
    const item = plan?.byId.get(itemId);
    if (plan && item && item.kind !== "feature") subject = featureOf(plan, itemId) ?? itemId;
  } catch {
    logDebug(["frontend"], "change request tab opened without the plan", {});
  }
  const target: FactoryTabTarget = { kind: "change_request", itemId: subject };
  if (subject !== itemId) requestTabView(factoryTabId(target), itemId);
  openFactoryTab(target);
}

/**
 * RMP-FR-NTCR / RMP-FR-YVXU: open the change request tab of a feature, or
 * focus the open one, with the row `rowId` selected where one is named.
 */
export function openFeatureChangeRequests(featureId: string, rowId: string | null = null): void {
  const target: FactoryTabTarget = { kind: "change_request", itemId: featureId };
  if (rowId) requestTabView(factoryTabId(target), rowId);
  openFactoryTab(target);
}

/**
 * CRA-FR-JPVI / RMP-FR-ECNC: open or focus the change request tab of a feature
 * with `text` in the composer of its discussion, which takes the focus. A text
 * that the author already wrote there stays. Nothing is sent.
 */
export async function openFeaturePlanning(featureId: string, text: string): Promise<boolean> {
  logInfo(["frontend"], "feature planning asked", { featureId });
  try {
    const target: FactoryDiscussionTarget = { kind: "factory", surface: "change_request", subject: featureId };
    const discussion = await api.openFactoryDiscussion(target);
    if (getDiscussionSession(discussion.id).body.trim() === "") setComposerBody(discussion.id, text);
    openFeatureChangeRequests(featureId);
    if (focusDiscussion(discussion.id, "composer") === "closed") requestPendingFocus(discussion.id, "composer");
    return true;
  } catch (e) {
    showFactoryRefusal("Planning not opened", e);
    return false;
  }
}

/**
 * FRT-FR-RMCU: open the run tab of one run, or focus the open one, on one view.
 * INB-FR-XMNU: an `entry` names a note or a follow-up that the tab brings into view.
 */
export function openRunTab(runId: string, view: RunTabView = "run", entry?: string): void {
  const target: FactoryTabTarget = { kind: "run", runId };
  const tabId = factoryTabId(target);
  if (entry) requestTabView(runEntryRequestId(tabId), entry);
  requestTabView(tabId, view);
  openFactoryTab(target);
}

/** INB-FR-XMNU: the request id that carries the entry a run tab brings into view. */
export function runEntryRequestId(tabId: string): string {
  return `${tabId}#entry`;
}
/** FDS-FR-WLNJ: the target of the roadmap discussion of a subject. */
export function roadmapTarget(subject: string | null): FactoryDiscussionTarget {
  return { kind: "factory", surface: "roadmap", subject };
}

/**
 * RMP-FR-HRGM / HLE-FR-RKBB: open the roadmap proposal tab. The tab reads its
 * discussion through `open_factory_discussion`, and it is identified by the
 * discussion id. A `draft` goes into the composer of the discussion, which
 * takes the focus. Nothing is sent.
 */
export async function openRoadmapProposal(
  subject: string | null,
  draft?: string,
): Promise<boolean> {
  logInfo(["frontend"], "roadmap proposal open started", { subject: subject !== null, draft: !!draft });
  try {
    const discussion = await api.openFactoryDiscussion(roadmapTarget(subject));
    if (draft !== undefined) {
      setComposerBody(discussion.id, draft);
      requestPendingFocus(discussion.id, "composer");
    }
    openFactoryTab({ kind: "roadmap", discussionId: discussion.id, subject });
    return true;
  } catch (e) {
    showFactoryRefusal("Roadmap proposal not opened", e);
    return false;
  }
}

// ---------------------------------------------------------------------------
// The requests of an HLD file
// ---------------------------------------------------------------------------

/** HLE-FR-ESMW / HLE-FR-MKCV: what an HLD file is asked to show when it opens. */
export interface HldRequest {
  gapFilter?: boolean;
  featureId?: string;
}

let hldRequests = new Map<string, HldRequest>();
let hldVersion = 0;
const hldListeners = new Set<() => void>();

function emitHld(): void {
  hldVersion += 1;
  for (const listener of hldListeners) listener();
}

/**
 * HLE-FR-ESMW / HLE-FR-MKCV: open an HLD file in its Editor tab, or focus the
 * tab that shows it, with a request that the tab takes once.
 */
export function openHldFile(path: string, request: HldRequest = {}): void {
  recordHldRequest(path, request);
  routes?.openFile(path);
}

/** HLE-FR-ESMW: keep a request for an HLD file that a caller opens itself. */
export function recordHldRequest(path: string, request: HldRequest): void {
  if (!request.gapFilter && !request.featureId) return;
  hldRequests = new Map(hldRequests).set(path, request);
  emitHld();
}

/** The request of an HLD file, taken. Null when there is none. */
export function takeHldRequest(path: string): HldRequest | null {
  const held = hldRequests.get(path) ?? null;
  if (held === null) return null;
  const next = new Map(hldRequests);
  next.delete(path);
  hldRequests = next;
  return held;
}

/** A counter that moves with each new request, for an HLD tab that is open. */
export function useHldRequestVersion(): number {
  return useSyncExternalStore(
    (listener) => {
      hldListeners.add(listener);
      return () => hldListeners.delete(listener);
    },
    () => hldVersion,
  );
}

/** Forget the routes and the requests. Tests only. */
export function resetFactoryTabsForTest(): void {
  routes = null;
  hldRequests = new Map();
  hldVersion = 0;
}
