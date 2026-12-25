/**
 * The Factory region of the Dashboard (`FRG-factory-region.md`): the header,
 * the HLD line, the decision inbox, the Delivery widget, and the work queue,
 * from top to bottom (FRG-FR-FEJR). The region decides nothing on its own:
 * each decision is a click of the author, sent to the core as one operation.
 *
 * The Factory Floor column (FRG-FR-NAOG) docks at the trailing side of the
 * whole Dashboard, so the Dashboard owns it. Its split controls and its toggle
 * (FRG-FR-ICHO) stand at the trailing end of the region header.
 */
import { useCallback, useMemo, useState, type ReactNode } from "react";

import { logDebug } from "../../logging";
import { routeFactory, type FactoryRoute, type FactoryRouteTargets } from "../../state/factoryRoutes";
import type { FactoryItem, FactoryState, InboxItem, InboxKind, ReleasedMilestone, ReleasedMilestones } from "../../types";
import { DecisionInbox } from "./DecisionInbox";
import { FactoryHeader } from "./FactoryHeader";
import { HldLine } from "./HldLine";
import { OldCoverageLine } from "./taskCoverage/OldCoverageLine";
import { WorkQueue } from "./WorkQueue";
import { BatchDecisionHost } from "./BatchDecision";
import {
  STEP_INBOX_KIND,
  featureComponents,
  hasHldFile,
  hldSteps,
  inComponent,
  sourceLine,
  type HldStep,
} from "./factoryModel";
import { queueMilestone } from "./queueModel";
import { useSpend, type FactoryData } from "./useFactoryData";

interface Props {
  data: FactoryData;
  /**
   * FRG-FR-PMVX: the Factory parts are shown. While they are not, the region
   * holds the Delivery widget alone, so the widget keeps its place in the tree
   * while the first reads are outstanding.
   */
  showFactory: boolean;
  /** DSH-FR-AHRJ: the Delivery widget, under the decision inbox. */
  delivery: ReactNode;
  deliveryAnswer: ReleasedMilestones | null;
  /** DSH-FR-DFDW: the selected milestone, or null. */
  selectedMilestone: string | null;
  /** FRG-FR-YHJH: the selected component, or null for Program. */
  component: string | null;
  onComponent: (name: string | null) => void;
  /** WQU-FR-ZVNH: the work queue shows the features delivered outside the Factory. */
  showDelivered: boolean;
  onShowDelivered: (on: boolean) => void;
  targets: FactoryRouteTargets;
  now: Date;
  /** FRG-FR-ICHO: the split controls and the toggle of the Factory Floor column. */
  floorControls?: ReactNode;
}

/**
 * FRG-FR-PMVX: the region is shown while the project has an HLD file or a
 * delivery source that is not `none`.
 */
export function factoryRegionVisible(data: FactoryData, deliveryAnswer: ReleasedMilestones | null): boolean {
  return hasHldFile(data.index.state.data) || (!!deliveryAnswer && deliveryAnswer.source.kind !== "none");
}

export function FactoryRegion({
  data,
  showFactory,
  delivery,
  deliveryAnswer,
  selectedMilestone,
  component,
  onComponent,
  showDelivered,
  onShowDelivered,
  targets,
  now,
  floorControls,
}: Props) {
  const index = data.index.state.data;
  const settings = data.settings.state.data;
  const components = settings?.components ?? [];
  // A component that the settings no longer name reads as Program.
  const shownComponent = component !== null && components.some((c) => c.name === component) ? component : null;
  const [kindFilter, setKindFilter] = useState<InboxKind | null>(null);

  const featureMap = useMemo(() => featureComponents(index), [index]);
  const keepItem = useCallback(
    (item: FactoryItem) => inComponent(item.hld, shownComponent, featureMap),
    [shownComponent, featureMap],
  );
  const keepInbox = useCallback(
    (item: InboxItem) => inComponent(item.featureIds, shownComponent, featureMap),
    [shownComponent, featureMap],
  );

  const route = useCallback((r: FactoryRoute) => routeFactory(r, targets), [targets]);

  // FRG-FR-QOFK: the region shows the state that the core returns.
  const { refresh: refreshState } = data.state;
  const onState = useCallback((next: FactoryState) => refreshState(() => Promise.resolve(next)), [refreshState]);
  const reload = useCallback(() => refreshState(), [refreshState]);

  const current = deliveryAnswer?.milestones.find((m) => m.current)?.itemId ?? null;
  // DSH-FR-DFDW: a restored selection that the plan does not hold, or not yet,
  // reads as no selection.
  const known = (id: string | null) =>
    id !== null && !!deliveryAnswer && deliveryAnswer.milestones.some((m) => m.itemId === id);
  const selected = known(selectedMilestone) ? selectedMilestone : null;
  const milestoneName = (id: string | null) =>
    id === null
      ? null
      : (deliveryAnswer?.milestones.find((m) => m.itemId === id)?.name ??
        data.plan.state.data?.byId.get(id)?.name ??
        id);

  // FRG-FR-DZQO: the selected milestone, or the project.
  const headerSpend = useSpend(
    "factory_spend",
    !showFactory ? null : selected ? { kind: "milestone", itemId: selected } : { kind: "project" },
  );
  // WQU-FR-PEJC: the selected milestone, or the current one.
  const queueId = queueMilestone(selected, current);
  const queueSpend = useSpend(
    "queue_spend",
    showFactory && queueId ? { kind: "milestone", itemId: queueId } : null,
  ).state;
  // FRG-FR-OIFA: the selected milestone with its release, for the limit dialog.
  const selectedRelease = (id: string): string | null =>
    (deliveryAnswer?.milestones.find((m) => m.itemId === id) as ReleasedMilestone | undefined)?.release ??
    data.plan.state.data?.byId.get(id)?.release ??
    null;
  const limitMilestone = selected
    ? { itemId: selected, name: milestoneName(selected) ?? selected, release: selectedRelease(selected) }
    : null;

  const steps = hldSteps(
    data.state.state.data,
    index,
    data.gaps.state.data,
    shownComponent,
    data.findings.state.data,
  );
  const lineError = data.state.state.error ?? data.index.state.error ?? data.gaps.state.error;

  // FRG-FR-SMQR.
  const activateStep = (step: HldStep) => {
    logDebug(["frontend"], "factory step activated", { step: step.key });
    const kind = STEP_INBOX_KIND[step.key];
    if (kind) {
      setKindFilter(kind);
      return;
    }
    if (step.key === "features") {
      const first = index?.files.find((f) => !f.missing)?.path;
      if (first) route({ kind: "hld_file", path: first, gapFilter: true });
      return;
    }
    if (step.key === "in_runs") route({ kind: "runs_panel" });
    if (step.key === "merged") route({ kind: "reconcile" });
  };

  // Each part keeps its place among the children whether it shows or not, so
  // the Delivery widget is not mounted again when the Factory parts appear.
  const region = (
    <section
      className="fac-region"
      data-testid={showFactory ? "factory-region" : undefined}
      aria-label={showFactory ? "Factory" : undefined}
    >
      {showFactory && (
        <FactoryHeader
          state={data.state.state}
          onState={onState}
          source={sourceLine(index, shownComponent)}
          components={components}
          component={shownComponent}
          onComponent={onComponent}
          spend={headerSpend.state}
          scopeName={milestoneName(selected) ?? "project"}
          milestone={limitMilestone}
          onSpendReload={headerSpend.reload}
          trailing={floorControls}
        />
      )}
      {showFactory && (
        <HldLine
          steps={steps}
          onActivate={activateStep}
          error={lineError}
          loading={data.state.state.loading || data.index.state.loading}
        />
      )}
      {/* FRG-FR-MFEZ. */}
      {showFactory && (
        <OldCoverageLine
          results={data.coverage.state.data}
          nameOf={(id) => data.plan.state.data?.byId.get(id)?.name ?? id}
          keep={(id) => {
            const item = data.state.state.data?.items.find((i) => i.itemId === id);
            return inComponent(item?.hld ?? [], shownComponent, featureMap);
          }}
          onOpen={(itemId) => route({ kind: "plan_feature", itemId })}
        />
      )}
      {showFactory && (
        <DecisionInbox
          inbox={data.inbox.state}
          index={index}
          plan={data.plan.state.data ?? null}
          kindFilter={kindFilter}
          onClearKindFilter={() => setKindFilter(null)}
          keep={keepInbox}
          onRoute={route}
          now={now}
        />
      )}
      {delivery}
      {showFactory && (
        <WorkQueue
          state={data.state.state}
          plan={data.plan.state}
          milestoneId={queueId}
          milestoneName={milestoneName(queueId)}
          spend={queueSpend}
          keep={keepItem}
          showDelivered={showDelivered}
          onShowDelivered={onShowDelivered}
          onState={onState}
          onReload={reload}
          onRoute={route}
        />
      )}
      {/* BTD-FR-ZBAB: the batch decision of the inbox and of the work queue. */}
      {showFactory && <BatchDecisionHost />}
    </section>
  );

  return region;
}
