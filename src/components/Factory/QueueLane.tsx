/**
 * One lane of the work queue with its chips and its menus
 * (`WQU-work-queue.md` WQU-FR-MKVU to WQU-FR-KKBS, WQU-FR-QVED, WQU-FR-SHRU,
 * WQU-FR-MMNV, WQU-FR-LVUN), and the group of the items on the shelf
 * (WQU-FR-PZSF).
 */
import { Fragment, useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent } from "react";

import { openGo } from "../../state/batchDecision";
import type { FactoryRoute } from "../../state/factoryRoutes";
import type { FactoryState, ShelfEntry } from "../../types";
import { OverflowMenu } from "../OverflowMenu";
import { formatRelative } from "../ProjectPicker";
import { PointMenu } from "../PointMenu";
import { levelLabel } from "./factoryModel";
import { takeOffShelf } from "./ItemDialogs";
import { useItemMenu } from "./itemMenu";
import { chipRoute, laneCanGo, needsStart, type QueueChip, type QueueLane } from "./queueModel";
import { ReleaseHold } from "./ReleaseHold";
import { hldMark } from "../../state/hldLinks";

interface LaneProps {
  lane: QueueLane;
  milestoneId: string | null;
  milestoneName: string | null;
  state: FactoryState;
  isGithub: boolean;
  /** The preview of a move is about this lane. */
  moved: boolean;
  dragProps: (itemId: string) => {
    draggable: boolean;
    onDragStart: (e: DragEvent) => void;
    onDragEnd: () => void;
    onDragOver: (e: DragEvent) => void;
    onDrop: (e: DragEvent) => void;
  };
  onMoveKey: (e: KeyboardEvent, itemId: string) => void;
  /** The name of an item of the plan. */
  nameOf: (itemId: string) => string;
  onState: (state: FactoryState) => void;
  onRoute: (route: FactoryRoute) => void;
}

export function Lane({ lane, milestoneId, milestoneName, state, isGithub, moved, dragProps, onMoveKey, nameOf, onState, onRoute }: LaneProps) {
  const [chipMenu, setChipMenu] = useState<{ chip: QueueChip; x: number; y: number; opener: HTMLElement } | null>(null);
  const isFeature = lane.kind === "feature";
  const ownLevel = state.autonomy.items.find((m) => m.itemId === lane.itemId)?.level ?? null;

  const goScope = isFeature ? { kind: "feature" as const, itemId: lane.itemId } : { kind: "items" as const, itemIds: [lane.itemId] };
  const go = () => openGo({ scope: goScope, name: lane.name });

  /** WQU-FR-UOQY: the items that a held chip waits for. */
  const heldTitle = (chip: QueueChip) =>
    chip.item.status === "held" ? `${chip.name}: held until ${chip.item.heldFor.map(nameOf).join(", ")} merges` : undefined;

  const chipEl = (chip: QueueChip) => (
    <Fragment key={chip.itemId}>
      <button
        type="button"
        className="fac-chip"
        data-tone={chip.tone ?? undefined}
        data-testid={`queue-chip-${chip.itemId}`}
        title={heldTitle(chip) ?? (isFeature ? chip.name : undefined)}
        onClick={() => onRoute(chipRoute(chip))}
        onKeyDown={(e) => onMoveKey(e, chip.itemId)}
        onContextMenu={(e: MouseEvent) => {
          e.preventDefault();
          e.stopPropagation();
          const at = e.currentTarget.getBoundingClientRect();
          setChipMenu({ chip, x: e.clientX || at.left, y: e.clientY || at.bottom, opener: e.currentTarget as HTMLElement });
        }}
        {...dragProps(chip.itemId)}
      >
        {isFeature ? `${chip.label} ${chip.word}` : chip.word}
      </button>
      {/* WQU-FR-UOQY: a hold that the author did not make is one click away. */}
      {chip.item.heldBy === "maintainer" && <ReleaseHold itemId={chip.itemId} name={chip.name} onState={onState} />}
      {/* WQU-FR-QVED: a ready chip starts its one item. */}
      {needsStart(chip.item) && (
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

  // The lane can go with the dialog, for example on the shelf. The queue then
  // takes the focus, so the keyboard stays in it.
  const laneRef = useRef<HTMLDivElement>(null);
  const queueRef = useRef<HTMLElement | null>(null);
  const { levels, mergeRules, shared, dialog } = useItemMenu({
    state,
    isGithub,
    onState,
    returnFocus: () => {
      queueRef.current = laneRef.current?.closest<HTMLElement>('[data-testid="work-queue"]') ?? null;
      return laneRef.current;
    },
    onDialogClosed: () =>
      requestAnimationFrame(() => {
        if (document.activeElement === document.body) (laneRef.current ?? queueRef.current)?.focus();
      }),
  });

  return (
    <>
    <div
      ref={laneRef}
      role="group"
      className="fac-lane"
      data-testid={`queue-lane-${lane.itemId}`}
      data-kind={lane.kind}
      data-moved={moved ? "true" : undefined}
      tabIndex={0}
      aria-label={lane.name}
      onKeyDown={(e) => onMoveKey(e, lane.itemId)}
      {...dragProps(lane.itemId)}
    >
      <span className="fac-lane__ids">{hldMark(lane.hld)}</span>
      {isFeature ? (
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
      {!isFeature && (
        <span className="chip-type" data-type={lane.kind}>
          {lane.kind}
        </span>
      )}
      {ownLevel && <span className="fac-queue__level">{levelLabel(ownLevel)}</span>}
      {lane.offHld && <span className="badge badge--warn">off-HLD</span>}
      {lane.scopeChanged && <span className="badge badge--warn">scope changed</span>}
      <span className="fac-lane__chips">
        {lane.toApprove ? (
          <button type="button" className="fac-chip" onClick={() => onRoute({ kind: "roadmap_proposal", itemId: lane.itemId })}>
            to approve
          </button>
        ) : (
          lane.chips.map(chipEl)
        )}
        {lane.tasksToApprove > 0 && <span className="badge badge--accent">{lane.tasksToApprove} to approve</span>}
      </span>
      <span className="fac-lane__acts">
        {laneCanGo(lane, state.unpublished.some((u) => u.featureId === lane.itemId)) && (
          <button type="button" className="btn btn--sm" data-testid={`queue-go-${lane.itemId}`} aria-label={`Go: ${lane.name}`} onClick={go}>
            Go…
          </button>
        )}
        <OverflowMenu
          floating
          label={`Actions of ${lane.name}`}
          toggleClassName="fac-lane__menu"
          entries={[
            ...levels(lane.itemId, milestoneName ? "Milestone level" : "Project level"),
            ...(isFeature ? mergeRules(lane.itemId) : []),
            ...shared(lane.itemId, lane.name),
          ]}
        />
      </span>
    </div>
    {/* Outside the lane: a key and a drag of a dialog are none of the lane. */}
    {chipMenu && (
      <PointMenu
        label={`Actions of ${chipMenu.chip.name}`}
        at={chipMenu}
        opener={chipMenu.opener}
        onClose={() => setChipMenu(null)}
        entries={[
          ...levels(chipMenu.chip.itemId, isFeature ? "Feature level" : milestoneName ? "Milestone level" : "Project level"),
          ...shared(chipMenu.chip.itemId, chipMenu.chip.name),
        ]}
      />
    )}
    {dialog}
    </>
  );
}

/** WQU-FR-PZSF: the items of the milestone that are on the shelf, in one closed group. */
export function ShelfGroup({
  rows,
  onState,
}: {
  rows: readonly { itemId: string; name: string; entry: ShelfEntry }[];
  onState: (state: FactoryState) => void;
}) {
  if (rows.length === 0) return null;
  return (
    <details className="fac-shelf" data-testid="queue-shelf">
      <summary>On the shelf · {rows.length}</summary>
      <ul className="fac-shelf__rows">
        {rows.map((row) => (
          <li key={row.itemId} className="fac-shelf__row">
            <span className="fac-shelf__name">{row.name}</span>
            <span className="fac-shelf__note" title={row.entry.note ?? undefined}>
              {row.entry.note}
            </span>
            {row.entry.until && <span className="fac-shelf__until">look again on {row.entry.until}</span>}
            <span className="fac-shelf__age">{formatRelative(row.entry.at)}</span>
            <button type="button" className="btn btn--ghost btn--sm" onClick={() => void takeOffShelf(row.entry.target, onState)}>
              Take off the shelf
            </button>
          </li>
        ))}
      </ul>
    </details>
  );
}

