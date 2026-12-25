/**
 * The one route function of the Factory surfaces (`FRG-factory-region.md`
 * FRG-FR-SMQR, `INB-decision-inbox.md` INB-FR-MMGR, INB-FR-LFYP, INB-FR-XMNU,
 * `WQU-work-queue.md` WQU-FR-KKBS).
 *
 * Each Factory surface names the place where the author decides, and this
 * module opens it. The HLD editor (`HLE-hld-editor.md`), the roadmap
 * proposal tab (`RMP-roadmap-proposal.md`), the change request tab
 * (`CRA-change-request-approval.md`), the run tab (`FRT-factory-run-tab.md`),
 * the batch decision (`BTD-batch-decision.md`), the merge decision tab
 * (`MGD-merge-decision.md`), the Reconcile tab (`RCT-reconcile-tab.md`), and
 * the Factory Floor (`FFL-factory-floor.md`) exist. Where a host gives no
 * target for a place, a route opens the nearest surface that does: the Runs
 * panel for a run, and the Map tab on its Delivery lens for a plan item.
 */
import { logDebug } from "../logging";
import type { GoScope } from "../types";

/** The place a Factory surface sends the author to. */
export type FactoryRoute =
  /** HLE-hld-editor.md: one HLD file, with the gap filter on where asked. */
  | { kind: "hld_file"; path: string; gapFilter?: boolean }
  /**
   * FRT-factory-run-tab.md: the run tab, on its question, failure, or cost gate
   * view. INB-FR-XMNU: `entry` names a note or a follow-up to bring into view.
   */
  | { kind: "run"; runId: string | null; view: RunTabView; entry?: string }
  /** RUN-runs.md: the Runs bottom panel. */
  | { kind: "runs_panel" }
  /** RMP-roadmap-proposal.md: the features of a milestone, or of a plan proposal. */
  | { kind: "roadmap_proposal"; itemId: string | null }
  /** CRA-change-request-approval.md: the change request of one item. */
  | { kind: "change_request"; itemId: string | null }
  /** BTD-batch-decision.md: the batch start of a milestone. */
  | { kind: "batch_decision"; itemId: string | null; itemIds: string[] }
  /** INB-FR-MMGR: the Go window with a scope. */
  | { kind: "go"; scope: GoScope; name: string }
  /** MGD-merge-decision.md: the merge of one task. */
  | { kind: "merge"; itemId: string | null; runId: string | null }
  /** RCT-reconcile-tab.md. */
  | { kind: "reconcile" }
  /** FFL-factory-floor.md: the card of one queue proposal or focus proposal. */
  | { kind: "queue_proposal"; proposalId: string | null }
  /** MDL-map-delivery-lens.md: one plan item, or the lens alone. */
  | { kind: "plan_item"; itemId: string | null }
  /** WQU-FR-HFMJ: the add flow of the Map Delivery lens, for one kind under one milestone. */
  | { kind: "plan_add"; milestoneId: string | null; itemKind: PlanAddKind }
  /** RMP-FR-VHAE: the full feature view of a feature that is in the plan. */
  | { kind: "plan_feature"; itemId: string };

/** FRT-FR-RMCU: the views the run tab opens on. */
export type RunTabView = "question" | "failure" | "cost_gate" | "run";

/** WQU-FR-HFMJ: the kinds that **Add…** of the work queue offers. */
export type PlanAddKind = "feature" | "task" | "defect";

/** The surfaces that exist today, which the shell gives to the Dashboard. */
export interface FactoryRouteTargets {
  /** Open a project file in the Editor, by its project-relative path. */
  openFile: (path: string) => void;
  /** Open the Runs bottom panel on one run. */
  openRun: (runId: string) => void;
  /** Open the Runs bottom panel. */
  openRuns: () => void;
  /** Open the Map tab on its Delivery lens, with one item selected or none. */
  showPlanItem: (itemId: string | null) => void;
  /** WQU-FR-HFMJ: add an item of one kind in the Map tab on its Delivery lens, under a milestone or at the top level. */
  addPlanItem?: (milestoneId: string | null, kind: PlanAddKind) => void;
  /** HLE-FR-ESMW: open an HLD file in its Editor tab, with the Gaps filter on where asked. */
  openHldFile?: (path: string, gapFilter: boolean) => void;
  /** RMP-FR-HRGM: open the roadmap proposal tab of a milestone, or of the project. */
  openRoadmap?: (itemId: string | null) => void;
  /** RMP-FR-VHAE: open the feature tab of a feature that is in the plan. */
  openPlanFeature?: (itemId: string) => void;
  /** CRA-FR-TSGD: open the change request tab of the feature of an item, with the item selected. */
  openChangeRequest?: (itemId: string) => void;
  /**
   * FRT-FR-RMCU: open the run tab of one run, on one view. INB-FR-XMNU: with
   * the entry of a note or a follow-up in view, where one is named.
   */
  openRunTab?: (runId: string, view: RunTabView, entry?: string) => void;
  /** BTD-FR-ZBAB: open the batch decision of some change requests. */
  openBatch?: (itemIds: string[]) => void;
  /** INB-FR-MMGR: open the Go window with a scope. */
  openGo?: (scope: GoScope, name: string) => void;
  /** MGD-FR-WNWC: open the merge decision tab of one task. */
  openMerge?: (itemId: string) => void;
  /** RCT-FR-TOFZ: open the Reconcile tab. */
  openReconcile?: () => void;
  /** INB-FR-LFYP: focus the card of one queue or focus proposal in the Factory Floor. */
  focusQueueProposal?: (proposalId: string) => void;
}

/** Open the place of `route`. The log record holds the kind of the route alone. */
export function routeFactory(route: FactoryRoute, targets: FactoryRouteTargets): void {
  logDebug(["frontend"], "factory route", { kind: route.kind });
  switch (route.kind) {
    case "hld_file":
      // HLE-FR-ESMW: the HLD line turns the Gaps filter of the outline on.
      if (targets.openHldFile) targets.openHldFile(route.path, route.gapFilter === true);
      else targets.openFile(route.path);
      return;
    case "run":
      // FRT-FR-RMCU: the run tab, on the view the route names.
      if (route.runId && targets.openRunTab) {
        if (route.entry) targets.openRunTab(route.runId, route.view, route.entry);
        else targets.openRunTab(route.runId, route.view);
      } else if (route.runId) targets.openRun(route.runId);
      else targets.openRuns();
      return;
    case "runs_panel":
      targets.openRuns();
      return;
    case "merge":
      // MGD-FR-WNWC: the merge decision tab of the task.
      if (route.itemId && targets.openMerge) targets.openMerge(route.itemId);
      else if (route.runId) targets.openRun(route.runId);
      else targets.showPlanItem(route.itemId);
      return;
    case "roadmap_proposal":
      // RMP-FR-HRGM: the roadmap proposal tab.
      if (targets.openRoadmap) targets.openRoadmap(route.itemId);
      else targets.showPlanItem(route.itemId);
      return;
    case "change_request":
      // CRA-FR-TSGD: the change request tab of the item's feature.
      if (route.itemId && targets.openChangeRequest) targets.openChangeRequest(route.itemId);
      else targets.showPlanItem(route.itemId);
      return;
    case "batch_decision":
      // BTD-FR-ZBAB: the batch decision of the change requests of the route.
      if (route.itemIds.length > 0 && targets.openBatch) targets.openBatch(route.itemIds);
      else targets.showPlanItem(route.itemId ?? route.itemIds[0] ?? null);
      return;
    case "go":
      if (targets.openGo) targets.openGo(route.scope, route.name);
      else targets.showPlanItem("itemId" in route.scope ? route.scope.itemId : null);
      return;
    case "reconcile":
      // FRG-FR-SMQR / RCT-FR-TOFZ: the Reconcile tab.
      if (targets.openReconcile) targets.openReconcile();
      else targets.showPlanItem(null);
      return;
    case "queue_proposal":
      // INB-FR-LFYP: the card of the proposal in the Factory Floor.
      if (route.proposalId && targets.focusQueueProposal) targets.focusQueueProposal(route.proposalId);
      else targets.showPlanItem(null);
      return;
    case "plan_item":
      targets.showPlanItem(route.itemId);
      return;
    case "plan_add":
      // WQU-FR-HFMJ: the add flow keeps the chosen kind. With no add target,
      // the lens shows the milestone.
      if (targets.addPlanItem) targets.addPlanItem(route.milestoneId, route.itemKind);
      else targets.showPlanItem(route.milestoneId);
      return;
    case "plan_feature":
      if (targets.openPlanFeature) targets.openPlanFeature(route.itemId);
      else targets.showPlanItem(route.itemId);
      return;
  }
}
