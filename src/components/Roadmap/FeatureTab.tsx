/**
 * The feature tab (`RMP-roadmap-proposal.md` RMP-FR-DNBG, RMP-FR-VHAE,
 * RMP-FR-WOTA): the full feature view as a tab. A tab of a proposal row shows
 * the view of the row with its decisions. A tab of a feature that is in the
 * plan reads its text from `load_feature_stories` and offers **Approve** or
 * **Revoke approval** and **Open stories**, except for stories in a Flow
 * description, which have nothing to open.
 *
 * Each feature tab is labelled with the name of its feature (RMP-FR-AEOG), its
 * outline and discussion column are resizable and the discussion column can be
 * hidden (RMP-FR-OZFI, RMP-FR-DTUN), and a plan proposal of its discussion is
 * reviewed over its text (RMP-FR-YUBK). A feature in the plan lists its change
 * requests in the outline (RMP-FR-NTCR, RMP-FR-YVXU), and its coverage card
 * under them (RMP-FR-JKKN).
 */
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import { openGo } from "../../state/batchDecision";
import { factoryColumn, factoryKindColumn } from "../../state/discussionColumn";
import { setFeatureOutlineWidth, useFeatureOutlineWidth } from "../../state/featureOutline";
import { loadFactoryPlan } from "../../state/factoryPlan";
import { showFactoryDone, showFactoryRefusal, showStatusNotSet } from "../../state/factoryToasts";
import { openFeatureChangeRequests, openFeaturePlanning, openProjectFile, relabelFactoryTab, roadmapTarget } from "../../state/factoryTabs";
import { useProjectAgents } from "../../state/agentRegistry";
import type { FactoryDiscussionTarget, FactoryTabTarget, ShelfTarget } from "../../types";
import { nicknameOf } from "../Editor/hld/useHldEditor";
import { ShelfDialog, shelfEntryOf, shelfWords, takeOffShelf } from "../Factory/ItemDialogs";
import { CoverageCard, useFeatureCoverage } from "../Factory/taskCoverage/CoverageCard";
import { coverageRequest } from "../Factory/taskCoverage/coverageModel";
import { useFactoryLoad } from "../Factory/useFactoryLoad";
import { NO_TASK_MARK, planRequest, unpublishedRowId } from "../Factory/tabs/craModel";
import { tasksOf } from "../Factory/tabs/tabModel";
import { useCrTitles, useDraftNames } from "../Factory/tabs/useCrTitles";
import { useDiscussionSplit } from "../DraftDiscussion";
import { SplitControls } from "../DraftDiscussion/SplitControls";
import { MapPlanReviewLayer } from "../MapPlanProposal";
import { parseFeatureBody } from "./featureBody";
import { issueUrl } from "./roadmapModel";
import { FeatureView, type ChangeRequestEntry, type FeatureSubject, type FeatureTabLayout } from "./FeatureView";
import { RoadmapDiscussion } from "./RoadmapDiscussion";
import { RowFeatureView } from "./RowFeatureView";
import { useRoadmap } from "./useRoadmap";

type RowTarget = Extract<FactoryTabTarget, { kind: "feature" }>;
type PlanTarget = Extract<FactoryTabTarget, { kind: "plan_feature" }>;

/**
 * RMP-FR-OZFI / RMP-FR-DTUN / RMP-FR-YUBK: the columns of a feature tab, and
 * its action row with the split presets and the discussion toggle. The split
 * and the hidden state are those of the surface kind `feature`.
 */
function useFeatureTabLayout(): { layout: FeatureTabLayout; toolbar: ReactNode } {
  const split = useDiscussionSplit(factoryKindColumn("feature"));
  const outlineWidth = useFeatureOutlineWidth();
  const layout: FeatureTabLayout = {
    outlineWidth,
    onOutlineWidth: setFeatureOutlineWidth,
    split,
    layer: <MapPlanReviewLayer placement="tab" />,
  };
  const toolbar = (
    <div className="editor__toolbar rmp-tab__toolbar">
      <div className="editor__band-surface" />
      <div className="editor__actions">
        <SplitControls
          ratio={split.view.ratio}
          hidden={split.view.hidden}
          onRatioChange={split.setRatio}
          onToggle={split.toggleDiscussion}
          toggleTestId="rmp-discussion-toggle"
        />
      </div>
    </div>
  );
  return { layout, toolbar };
}

/** RMP-FR-AEOG: the label of a feature tab is the name of its feature. */
function useFeatureLabel(target: FactoryTabTarget, name: string | null): void {
  useEffect(() => {
    if (name) relabelFactoryTab(target, name);
  }, [target, name]);
}

/** RMP-FR-DNBG: the feature tab of one proposal row. */
export function RowFeatureTab({ target }: { target: RowTarget }) {
  const roadmap = useRoadmap(target.discussionId);
  const agents = useProjectAgents();
  const card = roadmap.cards.find((c) => c.id === target.rowKey) ?? null;
  const discussionTarget = useMemo(() => roadmapTarget(null), []);
  const { layout, toolbar } = useFeatureTabLayout();
  useFeatureLabel(target, card?.name ?? null);
  if (roadmap.proposals === null) {
    return (
      <p className="rmp-note" role="status">
        {roadmap.unavailable ? "The roadmap proposal could not be read." : "Reading the feature…"}
      </p>
    );
  }
  return (
    <div className="rmp-feature-tab" data-testid="rmp-feature-tab">
      {toolbar}
      <RowFeatureView
        roadmap={roadmap}
        card={card}
        cards={card ? [card] : []}
        target={discussionTarget}
        agent={nicknameOf(agents, roadmap.state.data?.roles.planning ?? null)}
        overlay={false}
        onShow={() => {}}
        layout={layout}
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
  const agents = useProjectAgents();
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
  const { layout, toolbar } = useFeatureTabLayout();
  useFeatureLabel(target, plan.data?.byId.get(itemId)?.name ?? null);
  // RMP-FR-NTCR: the tasks of the feature, and its unpublished change requests.
  const tasks = useMemo(
    () => (state.data ? tasksOf(state.data, plan.data, itemId) : []),
    [state.data, plan.data, itemId],
  );
  const titles = useCrTitles(tasks);
  const draftIds = useMemo(
    () => (state.data?.unpublished ?? []).filter((u) => u.featureId === itemId && u.itemId === null).map((u) => u.draftId),
    [state.data, itemId],
  );
  const draftNames = useDraftNames(draftIds);
  const coverage = useFeatureCoverage(itemId);
  const [shelving, setShelving] = useState(false);
  const shelfTarget: ShelfTarget = { kind: "item", itemId };
  const shelved = shelfEntryOf(state.data?.shelf ?? [], shelfTarget);
  const changeRequests: ChangeRequestEntry[] = [
    ...tasks.map((t) => ({ key: t.itemId, title: titles.get(t.itemId) ?? plan.data?.byId.get(t.itemId)?.name ?? t.itemId, mark: null })),
    ...draftIds.map((id) => ({ key: unpublishedRowId(id), title: draftNames.get(id) ?? id, mark: NO_TASK_MARK })),
  ];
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
  const planner = nicknameOf(agents, state.data?.roles.planning ?? null) ?? "planner";
  // FOR-FR-RBYU: a feature that GitHub reports as done takes no approval.
  const deliveredOutside = item?.deliveredOutside === true;
  // RMP-FR-WOTA: stories in a Flow description have no file and no issue to open.
  const inFlowDescription = stories.data.source === "file" && stories.data.path === null;
  // The act of the press: a Retry repeats it, whatever the item is by then.
  const decide = async (approve: boolean) => {
    if (decidingRef.current) return;
    decidingRef.current = true;
    setDeciding(true);
    try {
      if (!approve) {
        const answer = await api.revokeFactoryApproval(itemId);
        if (showStatusNotSet(answer, () => void decide(approve))) return;
        showFactoryDone("Approval revoked", "The feature stays in the plan.");
      } else {
        const now = await api.getFactoryState();
        const answer = await api.approveFactoryItem(itemId, now.planRevision);
        if (showStatusNotSet(answer, () => void decide(approve))) return;
        showFactoryDone("Feature approved");
      }
    } catch (e) {
      logWarn(["frontend"], "plan feature decision refused", { approve });
      showFactoryRefusal(approve ? "Feature not approved" : "Approval not revoked", e);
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
      {toolbar}
      {shelving && <ShelfDialog target={shelfTarget} name={name} onClose={() => setShelving(false)} />}
      <FeatureView
        subject={subject}
        position={null}
        overlay={false}
        selectedScenario={scenario?.index ?? null}
        onSelectScenario={setScenario}
        barLine={shelved ? ["On the shelf", shelfWords(shelved)].filter(Boolean).join(" · ") : null}
        layout={layout}
        changeRequests={{ entries: changeRequests, onOpen: (key) => openFeatureChangeRequests(itemId, key) }}
        coverage={
          <CoverageCard
            featureId={itemId}
            result={coverage}
            hasChangeRequests={changeRequests.length > 0}
            agent={planner}
            onCheck={() => void openFeaturePlanning(itemId, coverageRequest(name))}
          />
        }
        actions={
          <>
            {/* RMP-FR-YVXU / RMP-FR-ECNC: a feature with nothing planned offers its planning. */}
            {state.data && plan.data && changeRequests.length === 0 ? (
              <button
                type="button"
                className="btn btn--sm"
                onClick={() => void openFeaturePlanning(itemId, planRequest(name))}
              >
                Plan with @{planner}…
              </button>
            ) : (
              <button type="button" className="btn btn--ghost btn--sm" onClick={() => openFeatureChangeRequests(itemId)}>
                Change requests
              </button>
            )}
            {!inFlowDescription && (
              <button type="button" className="btn btn--ghost btn--sm" onClick={() => void openStories()}>
                Open stories
              </button>
            )}
            <button
              type="button"
              className="btn btn--sm"
              disabled={deciding || (deliveredOutside && !approved)}
              title={deliveredOutside && !approved ? "GitHub reports this feature as done, so it takes no approval." : undefined}
              onClick={() => void decide(!approved)}
            >
              {approved ? "Revoke approval" : "Approve"}
            </button>
            {/* RMP-FR-DTPP, RMP-FR-XJCP: a feature on the shelf offers its way back in place of the Go. */}
            {shelved ? (
              <button type="button" className="btn btn--primary btn--sm" onClick={() => void takeOffShelf(shelfTarget)}>
                Take off the shelf
              </button>
            ) : (
              !deliveredOutside && (
                <>
                  <button type="button" className="btn btn--ghost btn--sm" onClick={() => setShelving(true)}>
                    Put on the shelf…
                  </button>
                  {changeRequests.length > 0 && (
                    <button
                      type="button"
                      className="btn btn--primary btn--sm"
                      data-testid="plan-feature-go"
                      onClick={() => openGo({ scope: { kind: "feature", itemId }, name })}
                    >
                      Go…
                    </button>
                  )}
                </>
              )
            )}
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
            hidden={layout.split.view.hidden}
            focusSignal={0}
            onShowCard={() => {}}
          />
        }
      />
    </div>
  );
}
