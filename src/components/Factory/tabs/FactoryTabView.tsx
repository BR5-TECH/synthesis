/**
 * The surface of a Factory tab (`TAB-tabs.md` TAB-FR-RHHY): the roadmap
 * proposal tab and the feature tab (`RMP-roadmap-proposal.md`), the change
 * request tab (`CRA-change-request-approval.md`), and the run tab
 * (`FRT-factory-run-tab.md`). The merge decision tab and the Reconcile tab are
 * later surfaces: until they exist, their tab shows a placeholder that names
 * the subject.
 */
import type { FactoryTabTarget } from "../../../types";
import { PlanFeatureTab, RowFeatureTab } from "../../Roadmap/FeatureTab";
import { RoadmapProposalTab } from "../../Roadmap/RoadmapProposalTab";
import { ChangeRequestTab } from "./ChangeRequestTab";
import { FactoryRunTab } from "./FactoryRunTab";

/** The words of the placeholder of a later surface. */
export function placeholderText(target: FactoryTabTarget): { title: string; subject: string | null } {
  switch (target.kind) {
    case "change_request":
      return { title: "Change request", subject: target.itemId };
    case "run":
      return { title: "Run", subject: target.runId };
    case "merge":
      return { title: "Merge decision", subject: target.itemId };
    case "reconcile":
      return { title: "Reconcile", subject: null };
    default:
      return { title: "Factory", subject: null };
  }
}

export function FactoryTabView({ target }: { target: FactoryTabTarget }) {
  switch (target.kind) {
    case "roadmap":
      return <RoadmapProposalTab target={target} />;
    case "feature":
      return <RowFeatureTab target={target} />;
    case "plan_feature":
      return <PlanFeatureTab target={target} />;
    case "change_request":
      return <ChangeRequestTab key={target.itemId} target={target} />;
    case "run":
      return <FactoryRunTab key={target.runId} target={target} />;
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
