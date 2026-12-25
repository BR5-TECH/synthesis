/**
 * One lane of the work queue with its chips and its menus
 * (`WQU-work-queue.md` WQU-FR-MKVU to WQU-FR-KKBS, WQU-FR-QVED, WQU-FR-SHRU,
 * WQU-FR-MMNV, WQU-FR-LVUN), and the group of the items on the shelf
 * (WQU-FR-PZSF).
 */
import { Fragment, useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent } from "react";

import { openUrl } from "@tauri-apps/plugin-opener";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { openGo } from "../../state/batchDecision";
import { factoryErrorCode } from "../../state/factoryErrors";
import type { FactoryRoute } from "../../state/factoryRoutes";
import { showFactoryRefusal } from "../../state/factoryToasts";
import type { FactoryLevel, FactoryState, MergeRule, ShelfEntry } from "../../types";
import { OverflowMenu, type OverflowMenuEntry } from "../OverflowMenu";
import { formatRelative } from "../ProjectPicker";
import { PointMenu } from "../PointMenu";
import { LEVELS, levelLabel } from "./factoryModel";
import { ExternalBlockerDialog, removeExternalBlocker, ShelfDialog, takeOffShelf } from "./ItemDialogs";
import { chipRoute, laneCanGo, needsStart, type QueueChip, type QueueLane } from "./queueModel";
import { ReleaseHold, releaseHold } from "./ReleaseHold";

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
  onLevel: (itemId: string, level: FactoryLevel | null) => Promise<void>;
  onState: (state: FactoryState) => void;
  onRoute: (route: FactoryRoute) => void;
}

const FLOW_REASON = "The plan must be a GitHub Project";

async function setMergeRule(itemId: string, rule: MergeRule | null, onState: (state: FactoryState) => void): Promise<void> {
  try {
    const next = await api.setFactoryMergeRule({ kind: "item", itemId }, rule);
    logInfo(["frontend"], "own merge rule changed", { rule: rule ?? "project" });
    onState(next);
  } catch (e) {
    logWarn(["frontend"], "own merge rule refused", { code: factoryErrorCode(e) });
    showFactoryRefusal("Merge rule not changed", e);
  }
}

export function Lane({ lane, milestoneId, milestoneName, state, isGithub, moved, dragProps, onMoveKey, nameOf, onLevel, onState, onRoute }: LaneProps) {
  const [dialog, setDialog] = useState<{ kind: "shelf" | "blocker"; itemId: string; name: string } | null>(null);
  const [chipMenu, setChipMenu] = useState<{ chip: QueueChip; x: number; y: number; opener: HTMLElement } | null>(null);
  const isFeature = lane.kind === "feature";
  const ownLevel = state.autonomy.items.find((m) => m.itemId === lane.itemId)?.level ?? null;

  /** WQU-FR-MMNV, WQU-FR-LVUN: the entries that a lane and a chip share. */
  const shared = (itemId: string, name: string): OverflowMenuEntry[] => {
    const item = state.items.find((i) => i.itemId === itemId);
    return [
      ...(item?.status === "held" ? [{ label: "Release", onSelect: () => void releaseHold(itemId, onState) }] : []),
      { label: "Put on the shelf…", onSelect: () => setDialog({ kind: "shelf", itemId, name }) },
      {
        label: "Waits for another project…",
        onSelect: () => setDialog({ kind: "blocker", itemId, name }),
        ...(isGithub ? {} : { disabled: FLOW_REASON }),
      },
      ...(item?.externalWaits ?? []).flatMap((wait) => [
        {
          label: `Open issue: ${wait.title}`,
          onSelect: () => void openUrl(wait.url).catch(() => logWarn(["frontend"], "external blocker not opened", {})),
        },
        { label: `Remove: ${wait.title}`, onSelect: () => void removeExternalBlocker(itemId, wait.url, onState) },
      ]),
    ];
  };
  /** WQU-FR-SHRU: the own level of an item, else the one above it. */
  const levels = (itemId: string, above: string): OverflowMenuEntry[] => {
    const own = state.autonomy.items.find((m) => m.itemId === itemId)?.level ?? null;
    return [
      { label: above, checked: own === null, onSelect: () => void onLevel(itemId, null) },
      ...LEVELS.map((l) => ({ label: l.label, checked: own === l.level, onSelect: () => void onLevel(itemId, l.level) })),
    ];
  };
  /** FMR-FR-FJRP: the own merge rule of a feature, else the one of the project. It changes also while its work runs. */
  const mergeRules = (itemId: string): OverflowMenuEntry[] => {
    const own = state.mergeRule.features.find((f) => f.itemId === itemId)?.rule ?? null;
    const set = (rule: MergeRule | null) => () => void setMergeRule(itemId, rule, onState);
    return [
      { label: "Merge: project rule", checked: own === null, onSelect: set(null) },
      { label: "Merge: ask me", checked: own === "ask", onSelect: set("ask") },
      { label: "Merge: when green", checked: own === "when_green", onSelect: set("when_green") },
    ];
  };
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
  const closeDialog = () => {
    const queue = laneRef.current?.closest<HTMLElement>('[data-testid="work-queue"]');
    setDialog(null);
    requestAnimationFrame(() => {
      if (document.activeElement === document.body) (laneRef.current ?? queue)?.focus();
    });
  };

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
      <span className="fac-lane__ids">{lane.hld.join(", ")}</span>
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
    {dialog?.kind === "shelf" && (
      <ShelfDialog target={{ kind: "item", itemId: dialog.itemId }} name={dialog.name} onClose={closeDialog} returnFocus={laneRef.current} onState={onState} />
    )}
    {dialog?.kind === "blocker" && (
      <ExternalBlockerDialog itemId={dialog.itemId} name={dialog.name} onClose={closeDialog} returnFocus={laneRef.current} onState={onState} />
    )}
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

