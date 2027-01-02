/**
 * The line of marks at the left of the Dashboard conversation
 * (`TLN-dashboard-timeline.md`): the days, and one mark for each
 * subject that was discussed on a day. It has no words at rest, and shows them on
 * hover and on focus.
 */
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";

import type { TimelineDay, TimelineMark } from "../../../types/conversation";
import { dateWords, footOf, marksOf, rowAt, timelineRows, topicTitles, type TimelineRow } from "./timelineModel";

const KIND_WORDS: Record<TimelineMark["kind"], string> = {
  decided: "Decided",
  open: "Open, a decision is expected",
  talk: "Talk, no decision needed",
};

const timeOf = (iso: string): string => {
  const at = new Date(iso);
  return `${String(at.getHours()).padStart(2, "0")}:${String(at.getMinutes()).padStart(2, "0")}`;
};

/** The local date of an instant, `YYYY-MM-DD`, as a day of the timeline has it. */
const localDay = (iso: string): string => {
  const at = new Date(iso);
  return `${at.getFullYear()}-${String(at.getMonth() + 1).padStart(2, "0")}-${String(at.getDate()).padStart(2, "0")}`;
};

/** TLN-FR-MWFH, TLN-FR-OSPC: the most titles that the details show. */
const SHOWN = 8;

function Titles({ titles }: { titles: readonly string[] }) {
  return (
    <>
      {titles.slice(0, SHOWN).map((title, at) => (
        <div key={at} className="dash-tip__fact">
          {title}
        </div>
      ))}
      {titles.length > SHOWN && <div className="dash-tip__fact">and {titles.length - SHOWN} more</div>}
    </>
  );
}

function Details({ row, today }: { row: TimelineRow; today: string }) {
  if (row.kind === "mark") {
    const { title, detail, at } = row.mark;
    return (
      <>
        <div className="dash-tip__title">{title}</div>
        {detail && <div className="dash-tip__fact">{detail}</div>}
        <Titles titles={topicTitles(row.mark)} />
        <div className="dash-tip__when">{footOf(row.mark, timeOf(at))}</div>
      </>
    );
  }
  const marks = marksOf(row);
  return (
    <>
      <div className="dash-tip__title">
        {row.kind === "day" ? dateWords(row.day.date, today) : `${row.label}, ${row.days.length} ${row.days.length === 1 ? "day" : "days"}`}
      </div>
      <Titles titles={marks.map((mark) => mark.title)} />
      {marks.length === 0 && <div className="dash-tip__fact">Nothing was discussed</div>}
    </>
  );
}

export interface TimelineSearch {
  open: boolean;
  query: string;
  commentIds: ReadonlySet<string>;
  /** The instants of the found messages. */
  times: readonly string[];
}

export function Timeline({
  days,
  today,
  readAt,
  readTopic = null,
  search,
  onMark,
  onDay,
}: {
  days: readonly TimelineDay[];
  /** The local date of today, `YYYY-MM-DD`. */
  today: string;
  /** TLN-FR-GSLE: the instant of the message in the middle of the view, or null at the end. */
  readAt: string | null;
  /** The topic of that message, where it has one. */
  readTopic?: string | null;
  /** TLN-FR-QTYX. */
  search: TimelineSearch | null;
  onMark: (mark: TimelineMark) => void;
  onDay: (day: TimelineDay) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const root = useRef<HTMLElement>(null);
  const [height, setHeight] = useState(Number.MAX_SAFE_INTEGER);
  const [opened, setOpened] = useState<string | null>(null);
  const [entry, setEntry] = useState<string | null>(null);
  const [near, setNear] = useState<{ key: string; top: number } | null>(null);
  const empty = days.length === 0;

  useLayoutEffect(() => {
    const el = box.current;
    if (!el || empty) return;
    const measure = () => {
      if (el.clientHeight > 0) setHeight(el.clientHeight);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [empty]);

  const rows = useMemo(() => timelineRows(days, today, height, opened), [days, today, height, opened]);
  const here = rowAt(rows, readAt, readTopic);

  // The ring stays in view where the line scrolls on its own (TLN-FR-GDGO).
  // Its own offset is set: `scrollIntoView` would move the page too.
  // TLN-FR-QSMU: a month or a day that the author opened comes into view in place
  // of it, and takes the focus, because the row of the fold is gone.
  const shownOpened = useRef<string | null>(null);
  useEffect(() => {
    const list = root.current;
    if (list && opened !== shownOpened.current) {
      shownOpened.current = opened;
      const first = list.querySelector<HTMLElement>(`[data-day^="${opened}"]`);
      if (first) {
        list.scrollTop = first.offsetTop - 12;
        first.querySelector("button")?.focus({ preventScroll: true });
        return;
      }
    }
    const row = list?.querySelector<HTMLElement>("[data-here]");
    if (!list || !row || list.scrollHeight <= list.clientHeight) return;
    list.scrollTop = row.offsetTop - list.clientHeight + row.offsetHeight + 12;
  }, [here, rows, opened]);

  const tip = useRef<HTMLDivElement>(null);
  // TLN-FR-MWFH: the details of the first and of the last mark stay in the page.
  useLayoutEffect(() => {
    const [el, frame] = [tip.current, box.current];
    if (!el || !frame || !near) return;
    const half = el.offsetHeight / 2;
    el.style.top = `${Math.max(half, Math.min(near.top, frame.clientHeight - half))}px`;
  });

  if (empty) return null;

  const searching = search !== null && search.open && search.query.trim() !== "";
  const foundDays = new Set((search?.times ?? []).map(localDay));
  const lit = (row: TimelineRow) =>
    marksOf(row).some((m) => (m.commentIds ?? [m.commentId]).some((id) => id !== null && search?.commentIds.has(id))) ||
    (row.kind === "day" ? foundDays.has(row.day.date) : row.kind !== "mark" && row.days.some((d) => foundDays.has(d.date)));

  const activate = (row: TimelineRow) => {
    if (row.kind === "mark") onMark(row.mark);
    else if (row.kind === "day") {
      if (row.folded) setOpened(row.key);
      else onDay(row.day);
    } else setOpened(row.key);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (e.key === "Escape" && near !== null) {
      e.stopPropagation();
      setNear(null);
      return;
    }
    if (step === undefined && e.key !== "Home" && e.key !== "End") return;
    const all = [...(root.current?.querySelectorAll<HTMLButtonElement>("button") ?? [])];
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    if (at < 0) return;
    e.preventDefault();
    all[e.key === "Home" ? 0 : e.key === "End" ? all.length - 1 : Math.max(0, Math.min(all.length - 1, at + (step ?? 0)))].focus();
  };
  /** TLN-FR-MWFH: the details stand beside the row, outside the part that scrolls. */
  const show = (key: string, el: HTMLElement) => {
    const frame = box.current?.getBoundingClientRect();
    const at = el.getBoundingClientRect();
    setNear({ key, top: frame ? at.top - frame.top + at.height / 2 : 0 });
  };
  /** The keys scroll to a row that is out of view, and its details go with it. */
  const onScroll = () => {
    const [frame, focused] = [box.current?.getBoundingClientRect(), document.activeElement];
    if (!near || near.key !== entry || !frame || !(focused instanceof HTMLElement) || !root.current?.contains(focused)) return setNear(null);
    const at = focused.getBoundingClientRect();
    if (at.top < frame.top || at.bottom > frame.bottom) setNear(null);
    else show(near.key, focused);
  };
  const hide = (key: string) => setNear((held) => (held?.key === key ? null : held));
  const open = rows.find((r) => r.key === near?.key);
  const tabStop = entry && rows.some((r) => r.key === entry) ? entry : here;

  return (
    <div ref={box} className="dash-timeline">
    <nav ref={root} className="dash-timeline__rows" onScroll={onScroll} aria-label="Days and topics" data-testid="timeline" onKeyDown={onKeyDown}>
      {rows.map((row) => {
        const name =
          row.kind === "mark"
            ? `${dateWords(row.day.date, today)}. ${KIND_WORDS[row.mark.kind]}. ${row.mark.title}`
            : row.kind === "day"
              ? `${dateWords(row.day.date, today)}${row.folded ? `, ${row.day.marks.length} ${row.day.marks.length === 1 ? "entry" : "entries"}. Open` : ""}`
              : `${row.label}, ${row.days.length} ${row.days.length === 1 ? "day" : "days"}. Open`;
        return (
          <div
            key={row.key}
            className="dash-timeline__row"
            data-row={row.kind}
            data-day={row.kind === "day" ? row.key : undefined}
            data-mark={row.kind === "mark" ? row.mark.kind : undefined}
            data-month={(row.kind === "day" && row.month !== null) || undefined}
            data-here={row.key === here || undefined}
            data-dim={(searching && !lit(row)) || undefined}
            onMouseEnter={(e) => show(row.key, e.currentTarget)}
            onMouseLeave={() => hide(row.key)}
          >
            <button
              type="button"
              aria-label={name}
              aria-current={row.key === here || undefined}
              tabIndex={row.key === tabStop ? 0 : -1}
              onFocus={(e) => {
                setEntry(row.key);
                show(row.key, e.currentTarget);
              }}
              onBlur={() => hide(row.key)}
              onClick={() => activate(row)}
            >
              {row.kind === "mark" ? (
                <i aria-hidden="true" />
              ) : (
                <b aria-hidden="true">
                  {row.label}
                  {row.kind === "day" && row.month && <small>{row.month}</small>}
                </b>
              )}
            </button>
          </div>
        );
      })}
    </nav>
      {open && near && (
        <div ref={tip} className="dash-tip dash-tip--aside" role="tooltip" style={{ top: near.top }}>
          <Details row={open} today={today} />
        </div>
      )}
    </div>
  );
}
