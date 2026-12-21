/**
 * The feature tab (`RMP-roadmap-proposal.md` RMP-FR-DNBG, RMP-FR-VHAE,
 * RMP-FR-WOTA): the full feature view as a tab. A tab of a proposal row shows
 * the view of the row with its decisions. A tab of a feature that is in the
 * plan reads its text from `load_feature_stories` and offers **Approve** or
 * **Revoke approval** and **Open stories**, except for stories in a Flow
 * description, which have nothing to open.
 */
import { useCallback, useMemo, useRef, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import { factoryColumn } from "../../state/discussionColumn";
import { loadFactoryPlan } from "../../state/factoryPlan";
import { showFactoryDone, showFactoryRefusal } from "../../state/factoryToasts";
import { openProjectFile, roadmapTarget } from "../../state/factoryTabs";
import { useProjectAgents } from "../../state/agentRegistry";
import type { FactoryDiscussionTarget, FactoryTabTarget } from "../../types";
import { nicknameOf } from "../Editor/hld/useHldEditor";
import { useFactoryLoad } from "../Factory/useFactoryLoad";
import { parseFeatureBody } from "./featureBody";
import { issueUrl } from "./roadmapModel";
import { FeatureView, type FeatureSubject } from "./FeatureView";
import { RoadmapDiscussion } from "./RoadmapDiscussion";
import { RowFeatureView } from "./RowFeatureView";
import { useRoadmap } from "./useRoadmap";

type RowTarget = Extract<FactoryTabTarget, { kind: "feature" }>;
type PlanTarget = Extract<FactoryTabTarget, { kind: "plan_feature" }>;

/** RMP-FR-DNBG: the feature tab of one proposal row. */
export function RowFeatureTab({ target }: { target: RowTarget }) {
  const roadmap = useRoadmap(target.discussionId);
  const agents = useProjectAgents();
  const card = roadmap.cards.find((c) => c.id === target.rowKey) ?? null;
  const discussionTarget = useMemo(() => roadmapTarget(null), []);
  if (roadmap.proposals === null) {
    return (
      <p className="rmp-note" role="status">
        {roadmap.unavailable ? "The roadmap proposal could not be read." : "Reading the feature…"}
      </p>
    );
  }
  return (
    <div className="rmp-feature-tab" data-testid="rmp-feature-tab">
      <RowFeatureView
        roadmap={roadmap}
        card={card}
        cards={card ? [card] : []}
        target={discussionTarget}
        agent={nicknameOf(agents, roadmap.state.data?.roles.planning ?? null)}
        overlay={false}
        onShow={() => {}}
      />
    </div>
  );
}

/** RMP-FR-WOTA / RMP-FR-ISEC: open the issue of a plan item in the browser. */
async function openIssue(itemId: string): Promise<void> {
  const url = issueUrl(itemId, await api.getDeliverySource());
  if (!url) throw new Error("The issue has no address.");
  await api.openTrackerLink(url);
}

/** RMP-FR-VHAE / RMP-FR-WOTA: the feature tab of a feature that is in the plan. */
export function PlanFeatureTab({ target }: { target: PlanTarget }) {
  const { itemId } = target;
  const loadStories = useCallback(() => api.loadFeatureStories(itemId), [itemId]);
  const stories = useFactoryLoad("feature_stories", loadStories, { enabled: true, key: itemId, events: ["factory"] });
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  const [scenario, setScenario] = useState<{ story: string | null; index: number } | null>(null);
  // RMP-FR-WOTA: one Approve or Revoke at a time.
  const [deciding, setDeciding] = useState(false);
  const decidingRef = useRef(false);
  const discussionTarget = useMemo<FactoryDiscussionTarget>(
    () => ({ kind: "factory", surface: "feature", subject: itemId }),
    [itemId],
  );
  const item = state.data?.items.find((i) => i.itemId === itemId) ?? null;
  const name = plan.data?.byId.get(itemId)?.name ?? itemId;
  const subject = useMemo<FeatureSubject | null>(() => {
    if (!stories.data) return null;
    return {
      state: "in plan",
      label: itemId,
      name,
      meta: item && item.hld.length > 0 ? `cites ${item.hld.join(", ")}` : "",
      doc: parseFeatureBody(stories.data.text),
      // FOR-FR-EXVF: a `file` source with no path is the description of a Flow feature.
      place: stories.data.source === "file" ? (stories.data.path ?? "Flow description") : "issue body",
    };
  }, [stories.data, itemId, name, item]);

  if (!stories.data) {
    return (
      <p className="rmp-note" role="status">
        {stories.error ?? "Reading the feature…"}
      </p>
    );
  }
  const approved = item?.approval === "approved";
  // FOR-FR-RBYU: a feature that GitHub reports as done takes no approval.
  const deliveredOutside = item?.deliveredOutside === true;
  // RMP-FR-WOTA: stories in a Flow description have no file and no issue to open.
  const inFlowDescription = stories.data.source === "file" && stories.data.path === null;
  const decide = async () => {
    if (decidingRef.current) return;
    decidingRef.current = true;
    setDeciding(true);
    try {
      if (approved) {
        await api.revokeFactoryApproval(itemId);
        showFactoryDone("Approval revoked", "The feature stays in the plan.");
      } else {
        const now = await api.getFactoryState();
        await api.approveFactoryItem(itemId, now.planRevision);
        showFactoryDone("Feature approved");
      }
    } catch (e) {
      logWarn(["frontend"], "plan feature decision refused", { approved });
      showFactoryRefusal(approved ? "Approval not revoked" : "Feature not approved", e);
    } finally {
      decidingRef.current = false;
      setDeciding(false);
    }
  };
  const openStories = async () => {
    try {
      if (stories.data?.source === "file" && stories.data.path) openProjectFile(stories.data.path);
      else await openIssue(itemId);
    } catch (e) {
      logWarn(["frontend"], "feature stories could not be opened", { source: stories.data?.source ?? "" });
      showFactoryRefusal("Stories not opened", e);
    }
  };
  return (
    <div className="rmp-feature-tab" data-testid="rmp-feature-tab">
      <FeatureView
        subject={subject}
        position={null}
        overlay={false}
        selectedScenario={scenario?.index ?? null}
        onSelectScenario={setScenario}
        barLine={null}
        actions={
          <>
            {!inFlowDescription && (
              <button type="button" className="btn btn--ghost btn--sm" onClick={() => void openStories()}>
                Open stories
              </button>
            )}
            <button
              type="button"
              className={approved ? "btn btn--sm" : "btn btn--primary btn--sm"}
              disabled={deciding || (deliveredOutside && !approved)}
              title={deliveredOutside && !approved ? "GitHub reports this feature as done, so it takes no approval." : undefined}
              onClick={() => void decide()}
            >
              {approved ? "Revoke approval" : "Approve"}
            </button>
          </>
        }
        discussion={
          <RoadmapDiscussion
            target={discussionTarget}
            column={factoryColumn(`plan-feature:${itemId}`)}
            discussionId=""
            selection={{
              itemId,
              ...(scenario?.story ? { story: scenario.story } : {}),
              ...(scenario ? { scenario: String(scenario.index + 1) } : {}),
            }}
            fallbackSees={[
              { kind: "feature", label: `${itemId} all stories`, ref: itemId },
              ...(item && item.hld.length > 0 ? [{ kind: "hld", label: `HLD ${item.hld.join(", ")}`, ref: null }] : []),
              { kind: "plan", label: "plan", ref: null },
              { kind: "isolation", label: "no source code", ref: null },
            ]}
            hidden={false}
            focusSignal={0}
            onShowCard={() => {}}
          />
        }
      />
    </div>
  );
}
