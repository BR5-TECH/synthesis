/**
 * The decision inbox (`INB-decision-inbox.md`): one list of what waits for the
 * author in the Factory, in the order of `list_factory_inbox`, under three group
 * headings. Each row opens the surface where the author decides. The one
 * decision that the inbox takes is the set of recommendations (INB-FR-REIS).
 */
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";

import { useCountdownClock } from "../../hooks/useCountdownClock";
import { inEditableRegion, isTextControl, targetElement } from "../../editableTarget";
import { logDebug } from "../../logging";
import type { FactoryPlan } from "../../state/factoryPlan";
import type { FactoryRoute } from "../../state/factoryRoutes";
import type { HldIndex, InboxItem, InboxKind } from "../../types";
import { WidgetNotice, type WidgetState } from "../dashboardWidget";
import { ageOf } from "./factoryModel";
import {
  GROUP_CUT,
  KIND_LOOK,
  actionOf,
  agentWaitsFact,
  groupToOpen,
  inboxRoute,
  keepSelection,
  goFacts,
  mergeFacts,
  recommended,
  recommendedWords,
  sections,
  type RecommendedItem,
} from "./inboxModel";
import { RecommendationList } from "./RecommendationList";

interface Props {
  inbox: WidgetState<InboxItem[]>;
  index: HldIndex | null;
  plan: FactoryPlan | null;
  /** INB-FR-VBTJ: the kind filter that the HLD line set, or null. */
  kindFilter: InboxKind | null;
  onClearKindFilter: () => void;
  /** INB-FR-VBTJ / FRG-FR-YHJH: whether an item shows under the selected component. */
  keep: (item: InboxItem) => boolean;
  onRoute: (route: FactoryRoute) => void;
  now: Date;
}

/** INB-FR-NGPZ: the target is a text field, so the keys of the inbox do nothing. */
function inTextField(target: EventTarget | null): boolean {
  const element = targetElement(target);
  return !!element && (isTextControl(element) || inEditableRegion(element));
}

/** INB-FR-SIYJ: the muted line of a row. */
function metaLine(item: InboxItem, plan: FactoryPlan | null, now: Date): string {
  const named = item.itemId ? (plan?.byId.get(item.itemId)?.name ?? item.itemId) : null;
  // A row whose title is its plan item does not name it again.
  const planItem = item.kind === "go" || named === item.title ? null : named;
  const age = ageOf(item.since, now) || null;
  return [
    item.featureIds.length > 0 ? item.featureIds.join(", ") : null,
    planItem,
    item.askedBy,
    // INB-FR-PJWW / INB-FR-OYWQ: what the row waits for.
    ...goFacts(item),
    ...mergeFacts(item),
    item.waitingCount > 0 ? `${item.waitingCount} ${item.waitingCount === 1 ? "task waits" : "tasks wait"}` : null,
    // DIB-FR-FSBB: a go with no instant of its own waits since the call.
    item.kind === "go" && age === "0 min" ? null : age,
  ]
    .filter(Boolean)
    .join(" · ");
}

export function DecisionInbox({
  inbox,
  index,
  plan,
  kindFilter,
  onClearKindFilter,
  keep,
  onRoute,
  now,
}: Props) {
  const items = useMemo(
    () => (inbox.data ?? []).filter((item) => keep(item) && (kindFilter === null || item.kind === kindFilter)),
    [inbox.data, keep, kindFilter],
  );
  const groups = useMemo(() => sections(items), [items]);
  // INB-FR-FBQS: the rows render again each minute while an agent waits.
  const waitClock = useCountdownClock(items.map((item) => item.liveUntil));
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [selected, setSelected] = useState<string | null>(null);
  const previous = useRef<InboxItem[]>([]);
  /** INB-FR-FGTX: the rows of the open recommendation list. */
  const [offered, setOffered] = useState<RecommendedItem[] | null>(null);
  const acceptRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  /** INB-FR-EHLV: the header action can go with the last recommendation. The list then takes the focus. */
  const closeOffers = () => {
    setOffered(null);
    requestAnimationFrame(() => {
      if (document.activeElement === document.body) (acceptRef.current ?? listRef.current)?.focus();
    });
  };
  const baseId = useId();
  const optionId = (itemId: string) => `${baseId}-row-${itemId}`;

  // INB-FR-KSJG: a row that is still in the new answer stays selected.
  // Otherwise the row at the same position is selected.
  useEffect(() => {
    setSelected((current) => keepSelection(previous.current, current, items));
    previous.current = items;
  }, [items]);

  // INB-FR-XWKE: a selected row in the hidden part of a group shows the whole
  // group, so the selection is never a row that the author cannot see.
  useEffect(() => {
    const group = groupToOpen(groups, expanded, selected);
    if (group !== null) setExpanded((s) => new Set(s).add(group));
  }, [groups, expanded, selected]);

  // INB-FR-NGPZ: the selected row stays in view.
  useEffect(() => {
    if (selected === null) return;
    document.getElementById(`${baseId}-row-${selected}`)?.scrollIntoView?.({ block: "nearest" });
  }, [baseId, selected]);

  /** INB-FR-XWKE: the rows of each group that are on screen, in order. */
  const visible = useMemo(
    () =>
      groups.flatMap((g) =>
        expanded.has(g.group) || g.items.length <= GROUP_CUT ? g.items : g.items.slice(0, GROUP_CUT),
      ),
    [groups, expanded],
  );

  const open = (item: InboxItem) => {
    const route = inboxRoute(item, index);
    logDebug(["frontend"], "inbox row activated", { kind: item.kind, routed: route !== null });
    if (route) onRoute(route);
  };

  // INB-FR-NGPZ: J, K, A, and Enter while the inbox has focus. The keys do
  // nothing while a text field has focus.
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.target instanceof HTMLButtonElement && e.target === acceptRef.current) return;
    if (inTextField(e.target) || e.metaKey || e.ctrlKey || e.altKey) return;
    const key = e.key.toLowerCase();
    if (key !== "j" && key !== "k" && key !== "a" && e.key !== "Enter") return;
    if (visible.length === 0) return;
    const at = visible.findIndex((item) => item.id === selected);
    if (key === "j" || key === "k") {
      e.preventDefault();
      const next = key === "j" ? Math.min(at + 1, visible.length - 1) : Math.max(at - 1, 0);
      setSelected(visible[at < 0 ? 0 : next].id);
      return;
    }
    if (at < 0) return;
    // Enter on a focused button of a row activates that button alone.
    if (e.key === "Enter" && e.target instanceof HTMLButtonElement) return;
    e.preventDefault();
    open(visible[at]);
  };

  const count = items.length;
  const offers = recommended(items);
  return (
    <>
    <section
      className="dash-widget fac-inbox"
      data-testid="decision-inbox"
      data-stale={inbox.stale ? "true" : undefined}
      aria-label="Decision inbox"
      onKeyDown={onKeyDown}
    >
      <div className="dash-widget__head fac-inbox__head">
        <span className="dash-widget__title fac-inbox__title">
          Decision inbox <span className="dash-widget__count">{inbox.data ? count : ""}</span>
        </span>
        {kindFilter !== null && (
          <button
            type="button"
            className="badge fac-inbox__filter"
            onClick={onClearKindFilter}
            aria-label={`Clear the filter ${KIND_LOOK[kindFilter].badge}`}
          >
            {KIND_LOOK[kindFilter].badge} ×
          </button>
        )}
        <span className="fac-keys" aria-hidden="true">
          <kbd className="kbd">J</kbd>
          <kbd className="kbd">K</kbd> move · <kbd className="kbd">A</kbd> open
        </span>
        {offers.length > 1 && (
          <button
            ref={acceptRef}
            type="button"
            className="btn btn--default btn--sm fac-inbox__accept"
            onClick={() => setOffered(offers)}
          >
            Accept {offers.length} recommendations…
          </button>
        )}
      </div>
      <div className="dash-widget__body">
        {inbox.error !== null ? (
          <WidgetNotice kind="error">The decision inbox could not be read. {inbox.error}</WidgetNotice>
        ) : inbox.loading ? (
          <WidgetNotice kind="loading">Loading…</WidgetNotice>
        ) : count === 0 ? (
          // INB-FR-CEOB: an inbox with no item. Under a kind filter, other items can still wait.
          <div className="fac-inbox__empty">
            {kindFilter !== null && (inbox.data ?? []).some(keep) ? "No item of this kind waits." : "Nothing waits for you."}
          </div>
        ) : (
          // INB-FR-NGPZ: one list box that holds the focus; the selected row is
          // its active descendant.
          <div
            className="fac-inbox__list"
            ref={listRef}
            role="listbox"
            aria-label="Decision inbox items"
            tabIndex={0}
            aria-activedescendant={
              selected !== null && visible.some((i) => i.id === selected) ? optionId(selected) : undefined
            }
          >
            {groups.map((g) => {
              const open_ = expanded.has(g.group) || g.items.length <= GROUP_CUT;
              const rows = open_ ? g.items : g.items.slice(0, GROUP_CUT);
              return (
                <div key={g.group} className="fac-inbox__group" role="group" aria-label={g.label}>
                  <div className="fac-inbox__group-label" aria-hidden="true">
                    {g.label}
                  </div>
                  {rows.map((item) => {
                    const look = KIND_LOOK[item.kind];
                    const meta = metaLine(item, plan, now);
                    // INB-FR-FBQS: a run question whose agent waits counts the minutes left.
                    const waits = agentWaitsFact(item, waitClock);
                    return (
                      <div
                        key={item.id}
                        id={optionId(item.id)}
                        role="option"
                        className="dash-row fac-inbox__row"
                        data-testid={`inbox-row-${item.id}`}
                        data-selected={item.id === selected ? "true" : undefined}
                        aria-selected={item.id === selected}
                        onClick={() => {
                          setSelected(item.id);
                          open(item);
                        }}
                      >
                        <span className={look.tone ? `badge badge--${look.tone}` : "badge"}>{look.badge}</span>
                        <span className="fac-inbox__text">
                          <span className="dash-row__name">{item.title}</span>
                          {(meta || waits) && (
                            <span className="fac-inbox__meta">
                              {meta && <span className="fac-inbox__meta-text">{meta}</span>}
                              {/* INB-FR-FBQS: the wait stays whole when the line is cut. */}
                              {waits && (
                                <span className="fac-inbox__meta-wait">
                                  {meta ? ` · ${waits}` : waits}
                                </span>
                              )}
                            </span>
                          )}
                          {/* INB-FR-YOZS. */}
                          {item.recommendation && (
                            <span className="fac-inbox__recommended">{recommendedWords(item.recommendation)}</span>
                          )}
                        </span>
                        {/* The row itself is the option that the keys activate, so its button takes no tab stop. */}
                        <button
                          type="button"
                          className="btn btn--ghost btn--sm"
                          tabIndex={-1}
                          onClick={(e) => {
                            e.stopPropagation();
                            setSelected(item.id);
                            open(item);
                          }}
                        >
                          {actionOf(item)}
                        </button>
                      </div>
                    );
                  })}
                  {!open_ && (
                    <button
                      type="button"
                      className="fac-inbox__more"
                      onClick={() => {
                        setExpanded((s) => new Set(s).add(g.group));
                        listRef.current?.focus();
                      }}
                    >
                      {g.items.length - GROUP_CUT} more
                    </button>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </section>
    {/* Outside the section, so that a key of the list is no key of the inbox. */}
    {offered && (
      <RecommendationList
        items={offered}
        returnFocus={acceptRef.current}
        onClose={closeOffers}
        onOpen={(item) => {
          setOffered(null);
          open(item);
        }}
      />
    )}
    </>
  );
}
