/**
 * One milestone in the side of the Dashboard (`WQU-work-queue.md`): **Who has
 * it** answers what is with the author, what is with agents, and what waits
 * (WQU-FR-IQXW). **Order** is the work queue in lanes, where the author moves
 * the work (`../../Factory/WorkQueue.tsx`).
 */
import { useMemo, useRef } from "react";

import * as api from "../../../api";
import type { QueueView } from "../../../state/dashboardView";
import type { FactoryPlan } from "../../../state/factoryPlan";
import type { FactoryRoute } from "../../../state/factoryRoutes";
import type { FactoryItem, FactoryState, Spend } from "../../../types";
import { OverflowMenu } from "../../OverflowMenu";
import type { WidgetState } from "../../dashboardWidget";
import { spendAmount } from "../../Factory/factoryModel";
import { useItemMenu } from "../../Factory/itemMenu";
import { useFactoryLoad } from "../../Factory/useFactoryLoad";
import { WorkQueue } from "../../Factory/WorkQueue";
import { Mark } from "../line/LineTrack";
import { dueWords, type LineMilestone, type TaskMark } from "../line/projectLineModel";

type Group = "you" | "agent" | "waits" | "none" | "merged" | "shelf";

const GROUPS: readonly { group: Group; label: string }[] = [
  { group: "you", label: "With you" },
  { group: "agent", label: "With agents" },
  { group: "waits", label: "Waits for other work" },
  { group: "none", label: "Not started" },
  { group: "merged", label: "Merged" },
  { group: "shelf", label: "On the shelf" },
];

/** WQU-FR-IQXW: the group of a mark. Failed work is with the author. */
export function groupOf(mark: TaskMark): Group {
  if (mark.kind === "failed") return "you";
  if (mark.kind === "waits" && mark.next === "on the shelf") return "shelf";
  return mark.kind;
}

export interface WhoRow {
  mark: TaskMark;
  feature: string | null;
  /** The item stands under a feature, so the level above it is that of the feature. */
  own: boolean;
}

/** WQU-FR-IQXW, WQU-FR-VRNY: the rows of each group, in the order of the line. */
export function whoGroups(milestone: LineMilestone): { group: Group; label: string; rows: WhoRow[] }[] {
  const rows = milestone.features.flatMap((f) =>
    f.marks.map((mark): WhoRow => ({ mark, feature: f.kind === "feature" && f.name !== mark.name ? f.name : null, own: f.kind === "feature" })),
  );
  return GROUPS.map(({ group, label }) => ({ group, label, rows: rows.filter((r) => groupOf(r.mark) === group) })).filter(
    // WQU-FR-IQXW: the first two groups say in words that they are empty.
    (g) => g.rows.length > 0 || g.group === "you" || g.group === "agent",
  );
}

function WhoHasIt({
  milestone,
  state,
  onState,
  onOpen,
  agent,
  onAsk,
}: {
  milestone: LineMilestone;
  agent: string;
  onAsk: (mark: TaskMark) => void;
  state: FactoryState | null;
  onState: (state: FactoryState) => void;
  onOpen: (mark: TaskMark) => void;
}) {
  const root = useRef<HTMLDivElement>(null);
  const source = useFactoryLoad("delivery_source", api.getDeliverySource, { enabled: true });
  const menu = useItemMenu({
    state,
    isGithub: source.data?.kind === "github",
    onState,
    returnFocus: () => root.current,
  });
  const groups = whoGroups(milestone);
  /** WQU-FR-WWIC: an ad-hoc item has no level and no entry of its own, as in **Order**. */
  const isAdhoc = (id: string) => state?.items.find((i) => i.itemId === id)?.kind === "adhoc";
  return (
    <div className="dash-who" ref={root} tabIndex={-1} data-testid="who-has-it">
      {groups.map(({ group, label, rows }) => (
        <section key={group} aria-label={label}>
          <h3 className="dash-who__head">
            {label} <span>{rows.length}</span>
          </h3>
          {rows.length === 0 ? (
            <p className="dash-who__none">{group === "you" ? "Nothing waits for you here." : "No agent works here now."}</p>
          ) : (
            <ul>
              {rows.map(({ mark, feature, own }) => (
                <li key={mark.id} className="dash-who__row">
                  <button type="button" onClick={() => onOpen(mark)}>
                    <Mark kind={mark.kind} />
                    <span className="dash-who__name">
                      {mark.name}
                      {feature && <small>{feature}</small>}
                    </span>
                    <span className="dash-who__next" data-tone={mark.kind}>
                      {mark.next}
                    </span>
                  </button>
                  {mark.itemId !== null && mark.kind !== "merged" && (
                    <OverflowMenu
                      floating
                      label={`Actions of ${mark.name}`}
                      toggleClassName="dash-who__menu"
                      entries={[
                        { label: `Ask ${agent}`, onSelect: () => onAsk(mark) },
                        ...(isAdhoc(mark.itemId)
                          ? []
                          : [...menu.levels(mark.itemId, own ? "Feature level" : "Milestone level"), ...menu.shared(mark.itemId, mark.name)]),
                      ]}
                    />
                  )}
                </li>
              ))}
            </ul>
          )}
        </section>
      ))}
      {menu.dialog}
    </div>
  );
}

/** WQU-FR-PEJC: the facts beside the name of the milestone. */
export function milestoneFact(milestone: LineMilestone, spend: Spend | null): string {
  return [
    `${milestone.merged} of ${milestone.total} merged`,
    milestone.due ? `due ${dueWords(milestone.due)}` : null,
    spend && spend.runs > 0 ? spendAmount(spend) : null,
  ]
    .filter(Boolean)
    .join(", ");
}

export function MilestoneView({
  milestone,
  view,
  onView,
  state,
  plan,
  spend,
  keep,
  showDelivered,
  onShowDelivered,
  onState,
  onReload,
  onRoute,
  onOpen,
  agent,
  onAsk,
  onOpenMap,
}: {
  milestone: LineMilestone;
  view: QueueView;
  onView: (view: QueueView) => void;
  state: WidgetState<FactoryState>;
  plan: WidgetState<FactoryPlan | null>;
  spend: WidgetState<Spend>;
  keep: (item: FactoryItem) => boolean;
  showDelivered: boolean;
  onShowDelivered: (on: boolean) => void;
  onState: (state: FactoryState) => void;
  onReload: () => void;
  /** WQU-FR-KKBS: open the place of an item. */
  onRoute: (route: FactoryRoute) => void;
  /** WQU-FR-VRNY: a row of **Who has it** was activated. */
  onOpen: (mark: TaskMark) => void;
  agent: string;
  /** DSD-FR-NELW: ask the agent about a row. */
  onAsk: (mark: TaskMark) => void;
  onOpenMap: () => void;
}) {
  const views = useMemo(
    () =>
      [
        { value: "who", label: "Who has it" },
        { value: "order", label: "Order" },
      ] as const,
    [],
  );
  return (
    <div className="dash-milestone" data-testid="milestone-view">
      <div className="dash-milestone__bar">
        <div className="dm-seg" role="radiogroup" aria-label="View of the milestone">
          {views.map(({ value, label }) => (
            <button
              key={value}
              type="button"
              role="radio"
              className="dm-seg__btn"
              aria-checked={view === value}
              onClick={() => onView(value)}
            >
              {label}
            </button>
          ))}
        </div>
        <button type="button" className="btn btn--ghost btn--sm" onClick={onOpenMap}>
          Open in the Map
        </button>
      </div>
      {view === "who" ? (
        <WhoHasIt milestone={milestone} state={state.data} onState={onState} onOpen={onOpen} agent={agent} onAsk={onAsk} />
      ) : (
        <WorkQueue
          state={state}
          plan={plan}
          milestoneId={milestone.id}
          milestoneName={milestone.name}
          spend={spend}
          keep={keep}
          showDelivered={showDelivered}
          onShowDelivered={onShowDelivered}
          onState={onState}
          onReload={onReload}
          onRoute={onRoute}
        />
      )}
    </div>
  );
}
