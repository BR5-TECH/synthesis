/**
 * The Delivery widget of the Dashboard (`DSH-dashboard.md` DSH-FR-AHRJ through
 * DSH-FR-YGWR): the project's milestones on one time axis, with today marked
 * and the current milestone picked out.
 *
 * The Dashboard owns the widget's loader state (`useWidget`), so the widget
 * takes part in DSH-FR-04, DSH-FR-08, and DSH-FR-19 like the others. This file
 * renders that state and holds the refresh events of DSH-FR-LGJT.
 */
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { listenProject } from "../projectEvents";
import * as api from "../api";
import * as events from "../events";
import { logDebug } from "../logging";
import { deliveryErrorCode, deliveryErrorMessage } from "../state/deliveryErrors";
import type { DeliveryMilestone, DeliveryMilestones, FlowItemState, ReleasedMilestone } from "../types";
import { WidgetNotice, type WidgetErrorText, type WidgetState } from "./dashboardWidget";
import {
  MILESTONE_MIN_WIDTH,
  type PlacedMilestone,
  initialScrollLeft,
  isDated,
  isPastDue,
  layoutTimeline,
  leafSegments,
  leafTotal,
  milestoneCountLine,
} from "./deliveryTimeline";

/** FLO-FR-KQCE: each state has a shape and a word, so no state is said in colour alone. */
const STATE_LOOK: Readonly<Record<FlowItemState, { shape: string; word: string }>> = {
  not_started: { shape: "○", word: "Not started" },
  drafting: { shape: "◔", word: "Drafting" },
  in_progress: { shape: "◑", word: "In progress" },
  done: { shape: "✓", word: "Done" },
  dropped: { shape: "–", word: "Dropped" },
};

/** The words of a leaf state in the bar's accessible name. */
const LEAF_WORD: Readonly<Record<FlowItemState, string>> = {
  done: "done",
  in_progress: "in progress",
  drafting: "drafting",
  not_started: "not started",
  dropped: "dropped",
};

/**
 * The height of one label row above the axis. It holds the current milestone
 * with its counts line on two lines (DSH-FR-BBRC) and its blocked mark
 * (DSH-FR-NNWM).
 */
const ROW_HEIGHT = 152;

/** DSH-FR-YGWR: a refused load shows its error text. The log carries the code alone. */
export const DELIVERY_ERROR_TEXT: WidgetErrorText = {
  describe: deliveryErrorMessage,
  code: deliveryErrorCode,
};

/** Whether an answer has the shape of `DeliveryMilestones`. */
function isAnswer(data: unknown): data is DeliveryMilestones {
  return (
    !!data &&
    typeof data === "object" &&
    Array.isArray((data as DeliveryMilestones).milestones) &&
    !!(data as DeliveryMilestones).source
  );
}

/**
 * DSH-FR-YAZR / DSH-FR-04: whether the widget is shown. It is hidden while the
 * source is `none` or the plan holds no milestone. A loading or failed widget
 * is shown, because an error is content (DSH-FR-18).
 */
export function deliveryHasContent(state: WidgetState<DeliveryMilestones>): boolean {
  if (state.loading || state.error !== null) return true;
  const data = state.data;
  return isAnswer(data) && data.source.kind !== "none" && data.milestones.length > 0;
}

/**
 * DSH-FR-LGJT: an open Dashboard reads again with `refresh` false on five
 * events, and with `refresh` true on `"github polling changed"`.
 */
export function useDeliveryRefreshEvents(refresh: (other?: () => Promise<DeliveryMilestones>) => void) {
  useEffect(() => {
    const again = () => refresh();
    const pending = [
      listenProject(events.DELIVERY_SOURCE_CHANGED, again),
      listenProject(events.GITHUB_DELIVERY_PLAN_CHANGED, again),
      events.onDraftsChanged(again),
      events.onGraduationRunChanged(again),
      events.onDashboardRecentlyEditedChanged(again),
      events.onGithubPollingChanged(() => refresh(() => api.loadDeliveryMilestones(true))),
    ];
    // One unlisten for each listener: the cleanup waits for a listen that
    // has not answered yet, so no unlisten runs twice.
    return () => {
      pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
    };
  }, [refresh]);
}

/** DSH-FR-YGWR: the time of a read, as the author's clock reads it. */
function readTime(readAt: string | null): string | null {
  if (!readAt) return null;
  const at = new Date(readAt);
  if (Number.isNaN(at.getTime())) return null;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())} ${pad(at.getHours())}:${pad(at.getMinutes())}`;
}

/** DSR-FR-RRDA: the release of a milestone, or null. */
export const releaseOf = (milestone: DeliveryMilestone): string | null =>
  (milestone as ReleasedMilestone).release ?? null;

/**
 * DSH-FR-DNIU: the label of a release. The release of the current milestone
 * adds `· this release`.
 */
export function releaseLabel(release: string, milestones: DeliveryMilestone[]): string {
  const current = milestones.find((m) => m.current);
  return current && releaseOf(current) === release ? `${release} · this release` : release;
}

/** The height of the row of release labels above the axis labels. */
const RELEASE_ROW = 26;

/** DSH-FR-DNIU: each release on the axis, from its first to its last milestone label. */
function releaseSpans(placed: PlacedMilestone[]): { release: string; left: number; right: number }[] {
  const spans = new Map<string, { release: string; left: number; right: number }>();
  for (const p of placed) {
    const release = releaseOf(p.milestone);
    if (release === null) continue;
    const right = p.labelLeft + MILESTONE_MIN_WIDTH - 8;
    const span = spans.get(release);
    if (span) {
      span.left = Math.min(span.left, p.labelLeft);
      span.right = Math.max(span.right, right);
    } else {
      spans.set(release, { release, left: p.labelLeft, right });
    }
  }
  return [...spans.values()];
}

/** DSH-FR-NNWM: the 6px bar of the leaf states, and `done/total`. */
function LeafBar({ milestone }: { milestone: DeliveryMilestone }) {
  const counts = milestone.leafCounts;
  const segments = leafSegments(counts);
  const total = leafTotal(counts);
  const label = segments.map((s) => `${s.count} ${LEAF_WORD[s.state]}`).join(", ");
  return (
    <div className="dash-delivery__leaves">
      <span className="dash-delivery__bar" role="img" aria-label={label} title={label}>
        {segments
          .filter((s) => s.count > 0)
          .map((s) => (
            <span
              key={s.state}
              className="dash-delivery__segment"
              data-state={s.state}
              style={{ flexGrow: s.count }}
            />
          ))}
      </span>
      <span className="dash-delivery__fraction">
        {counts.done}/{total}
      </span>
    </div>
  );
}

/**
 * DSH-FR-MFWR: the words of the map control, as its accessible name and its
 * tooltip. The tooltip is the native `title`: the scrollers of the widget clip
 * what overflows them, and a native tooltip is drawn outside of them.
 */
const MAP_CONTROL_LABEL = "Open in delivery map";

/**
 * DSH-FR-XEPT, DSH-FR-MFWR: the map control of a card. It is a button of its own
 * beside the card button, because a button inside a button is not valid. The
 * click does not reach the card button, so the card does not select the
 * milestone.
 */
function MapControl({ itemId, onOpenMap }: { itemId: string; onOpenMap: (itemId: string) => void }) {
  return (
    <span className="dash-delivery__map">
      <button
        type="button"
        className="dash-delivery__map-button"
        aria-label={MAP_CONTROL_LABEL}
        title={MAP_CONTROL_LABEL}
        data-testid={`delivery-map-${itemId}`}
        onClick={() => onOpenMap(itemId)}
      >
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true" focusable="false">
          <path
            d="M1.5 3.5 5.5 2v10.5l-4 1.5zM5.5 2l5 1.5V14l-5-1.5zM10.5 3.5 14.5 2v10.5l-4 1.5z"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.2"
            strokeLinejoin="round"
          />
        </svg>
      </button>
    </span>
  );
}

/** DSH-FR-NNWM / DSH-FR-BBRC: one milestone, on the axis or in the No date group. */
function MilestoneCard({
  milestone,
  today,
  onShow,
  onOpenMap,
  selected,
  style,
}: {
  milestone: DeliveryMilestone;
  today: string;
  /** DSH-FR-DFDW: the card was activated, so the milestone is selected. */
  onShow: (itemId: string) => void;
  /** DSH-FR-MFWR: the map control was activated. It does not select. */
  onOpenMap: (itemId: string) => void;
  /** DSH-FR-DFDW: the milestone is the selected one. */
  selected: boolean;
  style?: CSSProperties;
}) {
  const look = STATE_LOOK[milestone.state] ?? STATE_LOOK.not_started;
  const past = isPastDue(milestone, today);
  return (
    <div className="dash-delivery__card" style={style}>
      <button
        type="button"
        className="dash-delivery__milestone"
        data-current={milestone.current ? "true" : undefined}
        data-selected={selected ? "true" : undefined}
        aria-pressed={selected}
        data-testid={`delivery-milestone-${milestone.itemId}`}
        onClick={() => onShow(milestone.itemId)}
      >
        <span className="dash-delivery__name-line">
          <span className="dash-delivery__glyph" data-state={milestone.state} title={look.word} aria-hidden="true">
            {look.shape}
          </span>
          <span className="sr-only">{look.word}: </span>
          <span className="dash-delivery__name">{milestone.name}</span>
        </span>
        {isDated(milestone) && (
          <span className="dash-delivery__due" data-past={past ? "true" : undefined}>
            {milestone.due}
            {past && <span className="dash-delivery__past"> · past due</span>}
          </span>
        )}
        <LeafBar milestone={milestone} />
        {milestone.blockedLeaves > 0 && !milestone.current && (
          // DSH-FR-NNWM: blocked work is said in a shape and in words. The
          // current milestone says it in its counts line (DSH-FR-BBRC).
          <span className="dash-delivery__blocked" data-testid={`delivery-blocked-${milestone.itemId}`}>
            <span aria-hidden="true">⊘</span>
            {`\u00a0${milestone.blockedLeaves}\u00a0blocked`}
          </span>
        )}
        {milestone.current && (
          // DSH-FR-BBRC: the line wraps only after `·`, so a card of the
          // axis keeps its width and shows the two counts on two lines.
          <span className="dash-delivery__current-line">
            {`${milestone.leafCounts.inProgress}\u00a0in\u00a0progress\u00a0· ${milestone.blockedLeaves}\u00a0blocked`}
          </span>
        )}
      </button>
      <MapControl itemId={milestone.itemId} onOpenMap={onOpenMap} />
    </div>
  );
}

/**
 * DSH-FR-HVOQ: the milestones with no due date, in plan order, in one
 * horizontal track joined by a line. It scrolls when it is wider than the
 * widget, and each render of an answer first shows the current milestone.
 */
function MilestoneTrack({
  answer,
  milestones,
  today,
  labelled,
  onShow,
  onOpenMap,
  selected,
}: {
  answer: DeliveryMilestones;
  milestones: DeliveryMilestone[];
  today: string;
  /** Whether the track sits under an axis and so carries the No date label. */
  labelled: boolean;
  onShow: (itemId: string) => void;
  onOpenMap: (itemId: string) => void;
  selected: string | null;
}) {
  const scroller = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const current = el.querySelector<HTMLElement>('[data-current="true"]');
    if (!current) return;
    // The card's x in the track, measured on the screen: its offset parent is
    // its step, not the scroller.
    const x = current.getBoundingClientRect().left - el.getBoundingClientRect().left + el.scrollLeft;
    const max = Math.max(el.scrollWidth - el.clientWidth, 0);
    el.scrollLeft = Math.min(Math.max(x - el.clientWidth / 3, 0), max);
  }, [answer, milestones]);

  return (
    <div className="dash-delivery__nodate" data-testid="delivery-no-date" data-labelled={labelled ? "true" : undefined}>
      {labelled && <span className="dash-delivery__nodate-title">No date</span>}
      <div className="dash-delivery__track-scroller" ref={scroller} data-testid="delivery-no-date-scroller">
        <ol className="dash-delivery__steps">
          {trackGroups(milestones).map((group, i) => (
            <li
              key={`${group.release ?? ""}-${i}`}
              className="dash-delivery__release-group"
              data-release={group.release !== null ? "true" : undefined}
            >
              {/* DSH-FR-DNIU: the release label above its milestone labels. */}
              {group.release !== null && (
                <span className="dash-delivery__release" data-testid="delivery-release">
                  {releaseLabel(group.release, answer.milestones)}
                </span>
              )}
              <ol className="dash-delivery__steps">
                {group.milestones.map((m) => (
                  <li key={m.itemId} className="dash-delivery__step">
                    <MilestoneCard
                      milestone={m}
                      today={today}
                      onShow={onShow}
                      onOpenMap={onOpenMap}
                      selected={m.itemId === selected}
                    />
                  </li>
                ))}
              </ol>
            </li>
          ))}
        </ol>
      </div>
    </div>
  );
}

/** DSH-FR-DNIU: the milestones of the track in runs of one release, in plan order. */
function trackGroups(milestones: DeliveryMilestone[]) {
  const groups: { release: string | null; milestones: DeliveryMilestone[] }[] = [];
  for (const m of milestones) {
    const release = releaseOf(m);
    const last = groups[groups.length - 1];
    if (last && last.release === release) last.milestones.push(m);
    else groups.push({ release, milestones: [m] });
  }
  return groups;
}

/** DSH-FR-PLRL / DSH-FR-NZXN / DSH-FR-EWPI: the scrolling time axis. */
function Timeline({
  answer,
  milestones,
  today,
  onShow,
  onOpenMap,
  selected,
}: {
  /** The answer the milestones come from. Each new answer scrolls again. */
  answer: DeliveryMilestones;
  milestones: DeliveryMilestone[];
  today: string;
  onShow: (itemId: string) => void;
  onOpenMap: (itemId: string) => void;
  selected: string | null;
}) {
  const scroller = useRef<HTMLDivElement>(null);
  const [viewport, setViewport] = useState(0);

  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    setViewport(el.clientWidth);
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => setViewport(el.clientWidth));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const layout = useMemo(() => layoutTimeline(milestones, today, viewport), [milestones, today, viewport]);

  // DSH-FR-EWPI: each render of an answer first shows the current milestone,
  // or today where none is current.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    el.scrollLeft = initialScrollLeft(layout, el.clientWidth);
  }, [layout, answer]);

  const labelsHeight = layout.rows * ROW_HEIGHT;
  const releases = releaseSpans(layout.placed);
  return (
    <div className="dash-delivery__scroller" ref={scroller} data-testid="delivery-scroller">
      <div className="dash-delivery__track" style={{ width: layout.width }}>
        {/* DSH-FR-DNIU: one label above the milestone labels of each release. */}
        {releases.length > 0 && (
          <div className="dash-delivery__releases" style={{ height: RELEASE_ROW }}>
            {releases.map((r) => (
              <span
                key={r.release}
                className="dash-delivery__release dash-delivery__release--axis"
                data-testid="delivery-release"
                style={{ left: r.left, width: r.right - r.left }}
              >
                {releaseLabel(r.release, answer.milestones)}
              </span>
            ))}
          </div>
        )}
        <div className="dash-delivery__labels" style={{ height: labelsHeight }}>
          {layout.placed.map((p) => (
            <MilestoneCard
              key={p.milestone.itemId}
              milestone={p.milestone}
              today={today}
              onShow={onShow}
              onOpenMap={onOpenMap}
              selected={p.milestone.itemId === selected}
              style={{
                left: p.labelLeft,
                top: p.row * ROW_HEIGHT,
                width: MILESTONE_MIN_WIDTH - 8,
              }}
            />
          ))}
        </div>
        <div className="dash-delivery__axis" aria-hidden="true">
          {layout.placed.map((p) => (
            <span
              key={p.milestone.itemId}
              className="dash-delivery__tick"
              data-current={p.milestone.current ? "true" : undefined}
              style={{ left: p.x }}
            />
          ))}
        </div>
        <div className="dash-delivery__months" aria-hidden="true">
          {layout.months.map((m) => (
            <span key={m.label + m.x} className="dash-delivery__month" style={{ left: m.x }}>
              {m.label}
            </span>
          ))}
        </div>
        <div
          className="dash-delivery__today"
          data-testid="delivery-today"
          style={{ left: layout.todayX }}
        >
          <span className="dash-delivery__today-label">today</span>
        </div>
      </div>
    </div>
  );
}

interface DeliveryWidgetProps {
  state: WidgetState<DeliveryMilestones>;
  /** Today's calendar date, `YYYY-MM-DD`. */
  today: string;
  /** DSH-FR-YNTI: open the Delivery lens with one milestone selected, or the lens alone for null. */
  onShow: (itemId: string | null) => void;
  /** DSH-FR-DFDW: the selected milestone, or null. */
  selected?: string | null;
  /** DSH-FR-DFDW: select one milestone. */
  onSelect?: (itemId: string) => void;
}

/** DSH-FR-AHRJ: the full-width row of the Factory region, under the HLD line. */
export function DeliveryWidget({ state, today, onShow, selected = null, onSelect }: DeliveryWidgetProps) {
  const data = isAnswer(state.data) ? state.data : null;
  const milestones = useMemo(() => data?.milestones ?? [], [data]);
  // DSH-FR-HVOQ: one array per answer, so the track scrolls again only on a new answer.
  const undated = useMemo(() => milestones.filter((m) => !isDated(m)), [milestones]);
  const dated = milestones.length > undated.length;
  const answerStale = data?.stale === true;
  const readAt = answerStale ? readTime(data?.readAt ?? null) : null;

  // DSH-FR-YNTI: Open in Map, with the selected milestone where one is selected.
  const show = (itemId: string | null) => {
    logDebug(["frontend"], "dashboard delivery opened in map", { milestone: itemId !== null });
    onShow(itemId);
  };
  // DSH-FR-DFDW: activating a milestone selects it.
  const select = (itemId: string) => {
    logDebug(["frontend"], "dashboard delivery milestone selected", {});
    if (onSelect) onSelect(itemId);
    else onShow(itemId);
  };
  const shownSelection = selected !== null && milestones.some((m) => m.itemId === selected) ? selected : null;

  return (
    <section
      className="dash-widget dash-delivery"
      data-testid="dashboard-delivery"
      data-stale={state.stale || answerStale ? "true" : undefined}
      aria-label="Delivery"
    >
      <div className="dash-widget__head">
        <span className="dash-delivery__head">
          <span className="dash-widget__title dash-delivery__title">Delivery</span>
          {data?.planName && <span className="dash-delivery__plan">· {data.planName}</span>}
        </span>
        {state.stale ? (
          <span className="dash-widget__stale" title="Refreshing…">
            Refreshing…
          </span>
        ) : (
          answerStale && (
            <span className="dash-widget__stale" data-testid="delivery-stale">
              {readAt ? `Stale · read ${readAt}` : "Stale"}
            </span>
          )
        )}
        {milestones.length > 0 && (
          <span className="dash-widget__count dash-delivery__count">{milestoneCountLine(milestones)}</span>
        )}
        <button type="button" className="btn btn--ghost btn--sm" onClick={() => show(shownSelection)}>
          Open in Map
        </button>
      </div>
      <div className="dash-widget__body dash-delivery__body">
        {state.error !== null ? (
          <WidgetNotice kind="error">The delivery could not be read. {state.error}</WidgetNotice>
        ) : state.loading || !data ? (
          <WidgetNotice kind="loading">Loading…</WidgetNotice>
        ) : (
          <div className="dash-delivery__content">
            {/* DSH-FR-NZXN: no axis and no Today line where no milestone is dated. */}
            {dated && (
              <Timeline
                answer={data}
                milestones={milestones}
                today={today}
                onShow={select}
                onOpenMap={show}
                selected={shownSelection}
              />
            )}
            {undated.length > 0 && (
              <MilestoneTrack
                answer={data}
                milestones={undated}
                today={today}
                labelled={dated}
                onShow={select}
                onOpenMap={show}
                selected={shownSelection}
              />
            )}
          </div>
        )}
      </div>
    </section>
  );
}
