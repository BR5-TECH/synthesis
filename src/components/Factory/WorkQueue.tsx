/**
 * The work queue (`WQU-work-queue.md`): the features, tasks, and defects of one
 * milestone in lanes, in the order of `get_factory_state`, with the status of
 * each task. A move goes to the plan through the Factory, and the author sees
 * its effect before confirming it.
 */
import { Fragment, useMemo, useState, type DragEvent, type KeyboardEvent } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { factoryErrorCode } from "../../state/factoryErrors";
import type { FactoryPlan } from "../../state/factoryPlan";
import type { FactoryRoute, PlanAddKind } from "../../state/factoryRoutes";
import { showFactoryRefusal } from "../../state/factoryToasts";
import type { FactoryItem, FactoryLevel, FactoryState, Spend } from "../../types";
import { WidgetNotice, type WidgetState } from "../dashboardWidget";
import { LEVELS, levelLabel, spendAmount, spendTooltip } from "./factoryModel";
import { adhocRows, chipRoute, deliveredFeatures, lanesOf, movedPriority, type QueueChip, type QueueLane } from "./queueModel";
import { AdhocRow } from "./AdhocRow";
import { DeliveredLane } from "./DeliveredLane";
import { QueuePreviewPanel, useQueueMove } from "./QueueMove";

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
  // WQU-FR-QVED / BTD-FR-ZBAB: the ready items of the milestone and the ready ad-hoc items, which Start… offers to the batch decision.
  const ready = [
    ...lanes.flatMap((lane) => lane.chips.filter((c) => c.item.status === "ready").map((c) => c.itemId)),
    ...adhoc.filter((row) => row.chip.item.status === "ready").map((row) => row.itemId),
  ];
  const [dragged, setDragged] = useState<string | null>(null);

  const ownLevel = data?.autonomy.milestones.find((m) => m.itemId === milestoneId)?.level ?? null;

  // WQU-FR-SHRU: Project level removes the milestone's own level.
  const setLevel = async (value: string) => {
    if (!milestoneId) return;
    const level = value === PROJECT_LEVEL ? null : (value as FactoryLevel);
    try {
      const next = await api.setFactoryAutonomy({ kind: "milestone", itemId: milestoneId }, level);
      logInfo(["frontend"], "factory autonomy set", { scope: "milestone", level: level ?? "project" });
      onState(next);
    } catch (e) {
      logWarn(["frontend"], "factory autonomy refused", { scope: "milestone", code: factoryErrorCode(e) });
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

  const chipEl = (chip: QueueChip, laneKind: QueueLane["kind"]) => (
    <Fragment key={chip.itemId}>
      <button
        type="button"
        className="fac-chip"
        data-tone={chip.tone ?? undefined}
        data-testid={`queue-chip-${chip.itemId}`}
        title={laneKind === "feature" ? chip.name : undefined}
        onClick={() => onRoute(chipRoute(chip))}
        onKeyDown={(e) => onMoveKey(e, chip.itemId)}
        {...dragProps(chip.itemId)}
      >
        {laneKind === "feature" ? `${chip.label} ${chip.word}` : chip.word}
      </button>
      {/* WQU-FR-QVED: a ready chip starts its one item through the batch decision. */}
      {chip.item.status === "ready" && (
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          data-testid={`queue-chip-start-${chip.itemId}`}
          aria-label={`Start ${chip.name}`}
          onClick={() => onRoute({ kind: "batch_decision", itemId: milestoneId, itemIds: [chip.itemId] })}
        >
          Start
        </button>
      )}
    </Fragment>
  );

  const spendData = spend.data;
  return (
    <section
      className="dash-widget fac-queue"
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
        <button
          type="button"
          className="btn btn--sm"
          disabled={ready.length === 0}
          data-testid="queue-start"
          onClick={() => onRoute({ kind: "batch_decision", itemId: milestoneId, itemIds: ready })}
        >
          Start…
        </button>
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
        ) : lanes.length === 0 && adhoc.length === 0 ? (
          <WidgetNotice kind="empty">This milestone holds no work.</WidgetNotice>
        ) : (
          <>
          {lanes.map((lane) =>
            lane.deliveredOutside ? (
              <DeliveredLane key={lane.itemId} lane={lane} onRoute={onRoute} />
            ) : (
            <div
              key={lane.itemId}
              role="group"
              className="fac-lane"
              data-testid={`queue-lane-${lane.itemId}`}
              data-kind={lane.kind}
              data-moved={move.preview?.movedId === lane.itemId ? "true" : undefined}
              tabIndex={0}
              aria-label={lane.name}
              onKeyDown={(e) => onMoveKey(e, lane.itemId)}
              {...dragProps(lane.itemId)}
            >
              <span className="fac-lane__ids">{lane.hld.join(", ")}</span>
              {lane.kind === "feature" ? (
                // WQU-FR-MSPQ / RMP-FR-VHAE: a feature in the plan opens in the full feature view.
                <button
                  type="button"
                  className="fac-lane__name fac-lane__open"
                  title="Open the feature"
                  onClick={() => onRoute({ kind: "plan_feature", itemId: lane.itemId })}
                >
                  {lane.name}
                </button>
              ) : (
                <span className="fac-lane__name">{lane.name}</span>
              )}
              {lane.kind !== "feature" && (
                <span className="chip-type" data-type={lane.kind}>
                  {lane.kind}
                </span>
              )}
              {lane.offHld && <span className="badge badge--warn">off-HLD</span>}
              {lane.scopeChanged && <span className="badge badge--warn">scope changed</span>}
              <span className="fac-lane__chips">
                {lane.toApprove ? (
                  <button
                    type="button"
                    className="fac-chip"
                    onClick={() => onRoute({ kind: "roadmap_proposal", itemId: lane.itemId })}
                  >
                    to approve
                  </button>
                ) : (
                  lane.chips.map((chip) => chipEl(chip, lane.kind))
                )}
                {lane.tasksToApprove > 0 && (
                  <span className="badge badge--accent">{lane.tasksToApprove} to approve</span>
                )}
              </span>
            </div>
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
