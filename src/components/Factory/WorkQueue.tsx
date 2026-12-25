/**
 * The work queue (`WQU-work-queue.md`): the features, tasks, and defects of one
 * milestone in lanes, in the order of `get_factory_state`, with the status of
 * each task. A move goes to the plan through the Factory, and the author sees
 * its effect before confirming it.
 */
import { useMemo, useState, type DragEvent, type KeyboardEvent } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { factoryErrorCode } from "../../state/factoryErrors";
import type { FactoryPlan } from "../../state/factoryPlan";
import type { FactoryRoute, PlanAddKind } from "../../state/factoryRoutes";
import { showFactoryRefusal } from "../../state/factoryToasts";
import type { FactoryItem, FactoryLevel, FactoryState, Spend } from "../../types";
import { WidgetNotice, type WidgetState } from "../dashboardWidget";
import { LEVELS, levelLabel, spendAmount, spendTooltip } from "./factoryModel";
import { openGo } from "../../state/batchDecision";
import { OverflowMenu } from "../OverflowMenu";
import { adhocRows, deliveredFeatures, lanesOf, movedPriority, shelfOf } from "./queueModel";
import { AdhocRow } from "./AdhocRow";
import { DeliveredLane } from "./DeliveredLane";
import { Lane, ShelfGroup } from "./QueueLane";
import { QueuePreviewPanel, useQueueMove } from "./QueueMove";
import { useFactoryLoad } from "./useFactoryLoad";

interface Props {
  state: WidgetState<FactoryState>;
  plan: WidgetState<FactoryPlan | null>;
  milestoneId: string | null;
  milestoneName: string | null;
  spend: WidgetState<Spend>;
  keep: (item: FactoryItem) => boolean;
  /** WQU-FR-ZVNH: the queue shows the features delivered outside the Factory. */
  showDelivered: boolean;
  onShowDelivered: (on: boolean) => void;
  onState: (state: FactoryState) => void;
  onReload: () => void;
  onRoute: (route: FactoryRoute) => void;
}

/** WQU-FR-SVRZ. */
export const ORDER_NOTE =
  "Order comes from dependency edges, then priority. A move shows its effect before you confirm it.";

const PROJECT_LEVEL = "project";

export function WorkQueue({
  state,
  plan,
  milestoneId,
  milestoneName,
  spend,
  keep,
  showDelivered,
  onShowDelivered,
  onState,
  onReload,
  onRoute,
}: Props) {
  const data = state.data;
  const planData = plan.data;
  const lanes = useMemo(
    () => (data && planData && milestoneId ? lanesOf(data, planData, milestoneId, keep, showDelivered) : []),
    [data, planData, milestoneId, keep, showDelivered],
  );
  // WQU-FR-LMUC: the features of the milestone that are delivered outside the Factory.
  const deliveredCount = useMemo(
    () => (data && planData && milestoneId ? deliveredFeatures(data, planData, milestoneId, keep).length : 0),
    [data, planData, milestoneId, keep],
  );
  // WQU-FR-TSFA: the ad-hoc rows, whatever milestone is selected.
  const adhoc = useMemo(() => (data ? adhocRows(data, keep) : []), [data, keep]);
  const move = useQueueMove({ state: data, onState, onReload });
  const shelf = useMemo(
    () => (data && planData && milestoneId ? shelfOf(data, planData, milestoneId) : []),
    [data, planData, milestoneId],
  );
  // WQU-FR-LFBP: a Flow file holds no relation to an issue outside it.
  const source = useFactoryLoad("delivery_source", api.getDeliverySource, { enabled: true });
  const isGithub = source.data?.kind === "github";
  const release = milestoneId ? planData?.byId.get(milestoneId)?.release ?? null : null;
  const [dragged, setDragged] = useState<string | null>(null);

  const ownLevel = data?.autonomy.items.find((m) => m.itemId === milestoneId)?.level ?? null;

  // WQU-FR-SHRU: Project level removes the milestone's own level.
  const setLevel = async (value: string) => {
    if (milestoneId) await setLevelOf(milestoneId, value === PROJECT_LEVEL ? null : (value as FactoryLevel));
  };
  const setLevelOf = async (itemId: string, level: FactoryLevel | null) => {
    const scope = itemId === milestoneId ? "milestone" : "item";
    try {
      const next = await api.setFactoryAutonomy({ kind: "item", itemId }, level);
      logInfo(["frontend"], "factory autonomy set", { scope, level: level ?? "inherited" });
      onState(next);
    } catch (e) {
      logWarn(["frontend"], "factory autonomy refused", { scope, code: factoryErrorCode(e) });
      showFactoryRefusal("Autonomy not changed", e);
    }
  };

  // WQU-FR-XQVZ: Alt+↑ and Alt+↓ set a priority one step up or down.
  const onMoveKey = (e: KeyboardEvent, itemId: string) => {
    if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    e.stopPropagation();
    const current = planData?.byId.get(itemId)?.priority ?? "normal";
    const priority = movedPriority(current, e.key === "ArrowUp" ? "up" : "down");
    if (!priority) return;
    void move.start([{ kind: "set_priority", itemId, priority }], itemId);
  };

  // WQU-FR-XQVZ: a drop on another item proposes a dependency edge from that item.
  const dragProps = (itemId: string) => ({
    draggable: true,
    onDragStart: (e: DragEvent) => {
      e.stopPropagation();
      e.dataTransfer.setData("text/plain", itemId);
      e.dataTransfer.effectAllowed = "link";
      setDragged(itemId);
    },
    onDragEnd: () => setDragged(null),
    onDragOver: (e: DragEvent) => {
      if (dragged && dragged !== itemId) e.preventDefault();
    },
    onDrop: (e: DragEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const from = dragged;
      setDragged(null);
      if (!from || from === itemId) return;
      void move.start([{ kind: "add_edge", from: itemId, to: from }], from);
    },
  });

  const spendData = spend.data;
  return (
    <section
      className="dash-widget fac-queue"
      tabIndex={-1}
      data-testid="work-queue"
      data-stale={state.stale ? "true" : undefined}
      aria-label="Work queue"
      onKeyDown={(e) => {
        if (e.key === "Escape" && move.preview) {
          e.preventDefault();
          move.cancel();
        }
      }}
    >
      <div className="dash-widget__head fac-queue__head">
        <span className="dash-widget__title fac-queue__title">
          Work queue
          {milestoneName && <span className="fac-queue__milestone">{milestoneName}</span>}
          {ownLevel && <span className="fac-queue__level">{levelLabel(ownLevel)}</span>}
        </span>
        <div className="dm-seg" role="radiogroup" aria-label="Queue view">
          <button type="button" role="radio" className="dm-seg__btn" aria-checked="true">
            Lanes
          </button>
          {/* WQU-FR-PBWO: the switch stays on Lanes. */}
          <button
            type="button"
            role="radio"
            className="dm-seg__btn"
            aria-checked="false"
            onClick={() => onRoute({ kind: "plan_item", itemId: milestoneId })}
          >
            Graph
          </button>
        </div>
        <select
          className="input input--sm fac-queue__select"
          aria-label="Autonomy for this milestone"
          value={ownLevel ?? PROJECT_LEVEL}
          disabled={!milestoneId || !data}
          onChange={(e) => void setLevel(e.target.value)}
        >
          <option value={PROJECT_LEVEL}>Project level</option>
          {LEVELS.map((l) => (
            <option key={l.level} value={l.level}>
              {l.label}
            </option>
          ))}
        </select>
        {/* WQU-FR-HFMJ: the Map Delivery lens adds one item of the chosen kind under this milestone (MDL-FR-RPXW). */}
        <select
          className="input input--sm fac-queue__select"
          aria-label="Add…"
          value=""
          disabled={!milestoneId}
          onChange={(e) => {
            const itemKind = e.target.value as PlanAddKind | "";
            if (itemKind) onRoute({ kind: "plan_add", milestoneId, itemKind });
          }}
        >
          <option value="">Add…</option>
          <option value="feature">Feature</option>
          <option value="task">Task</option>
          <option value="defect">Defect</option>
        </select>
        {/* WQU-FR-ZVNH: the filter shows only where the milestone holds such a feature. */}
        {deliveredCount > 0 && (
          <button
            type="button"
            className="btn btn--sm"
            aria-pressed={showDelivered}
            data-testid="queue-delivered-toggle"
            onClick={() => {
              logInfo(["frontend"], "delivered outside filter changed", { on: !showDelivered });
              onShowDelivered(!showDelivered);
            }}
          >
            Delivered outside
          </button>
        )}
        {/* WQU-FR-QVED: a Go on the milestone, or on its release from the menu. */}
        <button
          type="button"
          className="btn btn--primary btn--sm"
          disabled={!milestoneId || !data}
          data-testid="queue-go"
          onClick={() => milestoneId && openGo({ scope: { kind: "milestone", itemId: milestoneId }, name: milestoneName ?? milestoneId })}
        >
          Go…
        </button>
        {release && (
          <OverflowMenu
            floating
            label="More for this milestone"
            entries={[
              { label: `Go on release ${release}…`, onSelect: () => openGo({ scope: { kind: "release", name: release }, name: `release ${release}` }) },
            ]}
          />
        )}
        {spendData && (
          <span
            className="fac-queue__spend"
            data-testid="queue-spend"
            data-reached={spendData.reached ? "true" : undefined}
            title={spendTooltip(spendData)}
          >
            {spendAmount(spendData).replace(" of ", " / ")}
          </span>
        )}
      </div>
      <div className="dash-widget__body fac-queue__body">
        {state.error !== null || plan.error !== null ? (
          <WidgetNotice kind="error">
            The work queue could not be read. {state.error ?? plan.error}
          </WidgetNotice>
        ) : state.loading || plan.loading ? (
          <WidgetNotice kind="loading">Loading…</WidgetNotice>
        ) : !milestoneId && adhoc.length === 0 ? (
          <WidgetNotice kind="empty">No milestone is selected.</WidgetNotice>
        ) : lanes.length === 0 && adhoc.length === 0 && shelf.length === 0 ? (
          <WidgetNotice kind="empty">This milestone holds no work.</WidgetNotice>
        ) : (
          <>
          {lanes.map((lane) =>
            lane.deliveredOutside ? (
              <DeliveredLane key={lane.itemId} lane={lane} onRoute={onRoute} />
            ) : (
              <Lane
                key={lane.itemId}
                lane={lane}
                milestoneId={milestoneId}
                milestoneName={milestoneName}
                state={data!}
                isGithub={isGithub}
                moved={move.preview?.movedId === lane.itemId}
                dragProps={dragProps}
                onMoveKey={onMoveKey}
                nameOf={(id) => planData?.byId.get(id)?.name ?? id}
                onLevel={setLevelOf}
                onState={onState}
                onRoute={onRoute}
              />
            ),
          )}
          {/* WQU-FR-TSFA: each ad-hoc item is one row after the defects, in queue order. */}
          {data &&
            adhoc.map((row) => (
              <AdhocRow
                key={row.itemId}
                row={row}
                planRevision={data.planRevision}
                onRoute={onRoute}
                onStart={(itemId) => onRoute({ kind: "batch_decision", itemId: milestoneId, itemIds: [itemId] })}
                onReload={onReload}
              />
            ))}
          </>
        )}
        {data && <ShelfGroup rows={shelf} onState={onState} />}
        <QueuePreviewPanel move={move} plan={planData} />
        {/* WQU-FR-LMUC: the muted count of the features that GitHub reports as done. */}
        {deliveredCount > 0 && (
          <p className="fac-queue__note" data-testid="queue-delivered-note">
            {deliveredCount} delivered outside the Factory
          </p>
        )}
        <p className="fac-queue__note">{ORDER_NOTE}</p>
      </div>
    </section>
  );
}
