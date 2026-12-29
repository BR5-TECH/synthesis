/**
 * The surface of a Factory tab (`TAB-tabs.md` TAB-FR-RHHY): the roadmap
 * proposal tab and the feature tab (`RMP-roadmap-proposal.md`), the task
 * tab (`CRA-task-approval.md`), the run tab
 * (`FRT-factory-run-tab.md`), the merge decision tab (`MGD-merge-decision.md`),
 * the Reconcile tab (`RCT-reconcile-tab.md`), and the request tab
 * (`RQT-request-tab.md`). A kind that this build does
 * not know shows a placeholder that names the subject.
 */
import type { FactoryTabTarget } from "../../../types";
import { PlanFeatureTab, RowFeatureTab } from "../../Roadmap/FeatureTab";
import { RoadmapProposalTab } from "../../Roadmap/RoadmapProposalTab";
import { ConflictsHere } from "../../Conflicts/ConflictsHere";
import { DriftTab } from "../../Drift/DriftTab";
import { FeatureTasksTab } from "./FeatureTasksTab";
import { FocusOnOpen } from "./FocusOnOpen";
import { FactoryRunTab } from "./FactoryRunTab";
import { MergeTab } from "./MergeTab";
import { ReconcileTab } from "./ReconcileTab";
import { RequestTab } from "./RequestTab";

/** The words of the placeholder of a later surface. */
export function placeholderText(target: FactoryTabTarget): { title: string; subject: string | null } {
  switch (target.kind) {
    case "change_request":
      return { title: "Task", subject: target.itemId };
    case "run":
      return { title: "Run", subject: target.runId };
    case "merge":
      return { title: "Merge decision", subject: target.itemId };
    case "reconcile":
      return { title: "Reconcile", subject: null };
    case "request":
      return { title: "Request", subject: target.requestId };
    case "conflicts":
      return { title: "Conflicts", subject: null };
    case "drift":
      return { title: "Drift", subject: null };
    default:
      return { title: "Factory", subject: null };
  }
}

/** TAB-FR-RHHY: the surface of the tab, and the marker that moves the focus into it when it opens. */
export function FactoryTabView({ target }: { target: FactoryTabTarget }) {
  return (
    <>
      <FactoryTabSurface target={target} />
      <FocusOnOpen />
    </>
  );
}

export function FactoryTabSurface({ target }: { target: FactoryTabTarget }) {
  switch (target.kind) {
    case "roadmap":
      return <RoadmapProposalTab target={target} />;
    case "feature":
      return <RowFeatureTab target={target} />;
    case "plan_feature":
      return <PlanFeatureTab target={target} />;
    case "change_request":
      return <FeatureTasksTab key={target.itemId} target={target} />;
    case "run":
      return <FactoryRunTab key={target.runId} target={target} />;
    case "merge":
      return <MergeTab key={target.itemId} target={target} />;
    case "reconcile":
      return <ReconcileTab />;
    case "request":
      return <RequestTab key={target.requestId} target={target} />;
    case "conflicts":
      return <ConflictsHere />;
    case "drift":
      return <DriftTab key={target.checkId} checkId={target.checkId} />;
    default: {
      const { title, subject } = placeholderText(target);
      return (
        <div className="fac-tab-placeholder" data-testid="factory-tab-placeholder">
          <h2 className="fac-tab-placeholder__title">{title}</h2>
          {subject && <p className="fac-tab-placeholder__subject">{subject}</p>}
          <p className="fac-tab-placeholder__note">This Factory surface is not available yet.</p>
        </div>
      );
    }
  }
}
