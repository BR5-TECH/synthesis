/**
 * The one route function of the Factory surfaces (`FRG-factory-region.md`
 * FRG-FR-SMQR, `INB-decision-inbox.md` INB-FR-MMGR, INB-FR-LFYP,
 * `WQU-work-queue.md` WQU-FR-KKBS).
 *
 * Each Factory surface names the place where the author decides, and this
 * module opens it. The HLD editor (`HLE-hld-editor.md`), the roadmap
 * proposal tab (`RMP-roadmap-proposal.md`), the change request tab
 * (`CRA-change-request-approval.md`), the run tab (`FRT-factory-run-tab.md`),
 * and the batch decision (`BTD-batch-decision.md`) exist. Some places do not
 * exist yet: the merge decision tab, the Reconcile tab, and the Factory Floor.
 * Until they exist, a route opens the nearest surface that does: the Runs
 * panel for a run, and the Map tab on its Delivery lens for a plan item. A
 * later surface changes this module only.
 */
import { logDebug } from "../logging";

/** The place a Factory surface sends the author to. */
export type FactoryRoute =
  /** HLE-hld-editor.md: one HLD file, with the gap filter on where asked. */
  | { kind: "hld_file"; path: string; gapFilter?: boolean }
  /** FRT-factory-run-tab.md: the run tab, on its question, failure, or cost gate view. */
  | { kind: "run"; runId: string | null; view: "question" | "failure" | "cost_gate" | "run" }
  /** RUN-runs.md: the Runs bottom panel. */
  | { kind: "runs_panel" }
  /** RMP-roadmap-proposal.md: the features of a milestone, or of a plan proposal. */
  | { kind: "roadmap_proposal"; itemId: string | null }
  /** CRA-change-request-approval.md: the change request of one item. */
  | { kind: "change_request"; itemId: string | null }
  /** BTD-batch-decision.md: the batch start of a milestone. */
  | { kind: "batch_decision"; itemId: string | null; itemIds: string[] }
  /** MGD-merge-decision.md: the merge of one task. */
  | { kind: "merge"; itemId: string | null; runId: string | null }
  /** RCT-reconcile-tab.md. */
  | { kind: "reconcile" }
  /** FFL-factory-floor.md: one queue proposal card. */
  | { kind: "queue_proposal"; proposalId: string | null }
  /** MDL-map-delivery-lens.md: one plan item, or the lens alone. */
  | { kind: "plan_item"; itemId: string | null }
  /** RMP-FR-VHAE: the full feature view of a feature that is in the plan. */
  | { kind: "plan_feature"; itemId: string };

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
  /** HLE-FR-ESMW: open an HLD file in its Editor tab, with the Gaps filter on where asked. */
  openHldFile?: (path: string, gapFilter: boolean) => void;
  /** RMP-FR-HRGM: open the roadmap proposal tab of a milestone, or of the project. */
  openRoadmap?: (itemId: string | null) => void;
  /** RMP-FR-VHAE: open the feature tab of a feature that is in the plan. */
  openPlanFeature?: (itemId: string) => void;
  /** CRA-FR-TSGD: open the change request tab of the feature of an item, with the item selected. */
  openChangeRequest?: (itemId: string) => void;
  /** FRT-FR-RMCU: open the run tab of one run, on one view. */
  openRunTab?: (runId: string, view: "question" | "failure" | "cost_gate" | "run") => void;
  /** BTD-FR-ZBAB: open the batch decision of some change requests. */
  openBatch?: (itemIds: string[]) => void;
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
      if (route.runId && targets.openRunTab) targets.openRunTab(route.runId, route.view);
      else if (route.runId) targets.openRun(route.runId);
      else targets.openRuns();
      return;
    case "runs_panel":
      targets.openRuns();
      return;
    case "merge":
      if (route.runId) targets.openRun(route.runId);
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
    case "reconcile":
    case "queue_proposal":
      targets.showPlanItem(null);
      return;
    case "plan_item":
      targets.showPlanItem(route.itemId);
      return;
    case "plan_feature":
      if (targets.openPlanFeature) targets.openPlanFeature(route.itemId);
      else targets.showPlanItem(route.itemId);
      return;
  }
}
