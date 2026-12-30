/**
 * The track of the project line (`PRL-project-line.md` PRL-FR-LNNO,
 * PRL-FR-UTNW). One set of details stands under the
 * track for the stop that has the pointer or the focus: the track can scroll
 * sideways, and details inside it would be cut.
 */
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";

import type { SideThing } from "../../../state/dashboardView";
import { sameThing } from "../../../state/dashboardView";
import { showCurrent, useKeptFocus } from "./lineFocus";
import { FOLD_NAMES, foldedStopsOf, Mark, stopsOf, type LineTarget, type Meter, type Stop } from "./lineStops";
import type { ProjectLineModel } from "./projectLineModel";

export { Mark, type LineTarget };

/** PRL-FR-HIZV: the bar of the current milestone, in the tones of the marks. */
function Bar({ meter }: { meter: Meter }) {
  return (
    <span className="dash-meter" aria-hidden="true">
      {(["merged", "you", "agent", "failed"] as const).map(
        (kind) => meter[kind] > 0 && <i key={kind} data-kind={kind} style={{ width: `${(100 * meter[kind]) / meter.total}%` }} />,
      )}
    </span>
  );
}

export function LineTrack({
  model,
  full,
  room,
  agent,
  readAt,
  shown,
  onOpen,
}: {
  model: ProjectLineModel;
  /** PRL-FR-YOOZ: the full form, with names, words, and dates. */
  full: boolean;
  /** The buttons at the end of the row take more room, so the line is measured again. */
  room: boolean;
  /** The nickname of the default agent. */
  agent: string;
  /** PRL-FR-WZTB: when a stale plan was read, in words. */
  readAt: string | null;
  /** PRL-FR-CFOE: what the side shows. */
  shown: SideThing | null;
  onOpen: (target: LineTarget) => void;
}) {
  const track = useRef<HTMLDivElement>(null);
  const root = useRef<HTMLDivElement>(null);
  const tip = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState<{ key: string; x: number } | null>(null);
  const [choosing, setChoosing] = useState<string | null>(null);
  const [entry, setEntry] = useState<string | null>(null);
  // PRL-FR-LNNO: where the line with every stop does not fit, it folds. `width`
  // is the width of the row at which it did not fit, and each `level` over one
  // names less (PRL-FR-GEQS).
  const [fold, setFold] = useState<{ sig: string; width: number; level: number } | null>(null);
  const all = stopsOf(model, agent, readAt);
  const sig = `${full}:${room}:${all.map((s) => `${s.key}:${typeof s.word === "string" ? s.word : ""}`).join("|")}`;
  const level = fold?.sig === sig ? fold.level : 0;
  const folded = level > 0;
  // The thin form names no feature, so it folds one time.
  const levels = full ? FOLD_NAMES.length : 1;
  const stops: Stop[] = folded ? foldedStopsOf(model, agent, readAt, full, FOLD_NAMES[level - 1]) : all;
  useKeptFocus(root);

  const measure = useCallback(() => {
    const el = track.current;
    const row = root.current?.parentElement;
    if (!el || !row) return;
    const width = row.clientWidth;
    const over = el.scrollWidth > el.clientWidth + 1;
    setFold((held) => {
      if (held?.sig !== sig) return over ? { sig, width, level: 1 } : held;
      // A folded row that grew shows every stop again, and it is measured once more.
      if (width > held.width) return null;
      return over && held.level < levels ? { sig, width, level: held.level + 1 } : held;
    });
  }, [sig, levels]);
  const currentKey = model.milestones.find((m) => m.current)?.id ?? null;
  useLayoutEffect(() => {
    measure();
    const row = root.current?.parentElement;
    if (typeof ResizeObserver === "undefined" || !track.current || !row) return;
    const observer = new ResizeObserver(() => {
      measure();
      showCurrent(track.current, currentKey);
    });
    observer.observe(track.current);
    observer.observe(row);
    return () => observer.disconnect();
  }, [level, measure, currentKey]);
  useEffect(() => showCurrent(track.current, currentKey), [currentKey, full, level]);

  const show = (stopKey: string, el: HTMLElement) => {
    const box = root.current?.getBoundingClientRect();
    const at = el.getBoundingClientRect();
    setNear({ key: stopKey, x: box ? at.left + at.width / 2 - box.left : 0 });
  };
  const hide = () => {
    setNear(null);
    setChoosing(null);
  };

  // The details stay inside the line at both ends.
  useLayoutEffect(() => {
    const el = tip.current;
    const box = root.current;
    if (!el || !box || !near) return;
    const half = el.offsetWidth / 2;
    const max = box.clientWidth - half - 8;
    el.style.left = `${Math.max(half + 8, Math.min(max, near.x))}px`;
  }, [near, choosing]);

  const buttons = () => [...(track.current?.querySelectorAll<HTMLButtonElement>("button[data-stop]") ?? [])];
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape" && near) {
      e.stopPropagation();
      hide();
      return;
    }
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft" && e.key !== "Home" && e.key !== "End") return;
    const all = buttons();
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    if (at < 0) return;
    e.preventDefault();
    const next =
      e.key === "Home" ? 0 : e.key === "End" ? all.length - 1 : at + (e.key === "ArrowRight" ? 1 : -1);
    const stop = all[Math.max(0, Math.min(all.length - 1, next))];
    stop.focus();
    stop.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  };

  const isShown = (stop: Stop) =>
    stop.key === "hld"
      ? shown?.kind === "document" && model.hld.files.includes(shown.path)
      : stop.target?.kind === "side" && !stop.key.startsWith("other:") && !stop.key.startsWith("fold:") && sameThing(stop.target.thing, shown);
  const tabStop = entry && stops.some((s) => s.key === entry) ? entry : (currentKey ?? stops[0]?.key);
  const open = stops.find((s) => s.key === near?.key);

  return (
    <div className="dash-track" ref={root} onKeyDown={onKeyDown} onMouseLeave={hide}>
      <div
        ref={track}
        className="dash-track__row"
        role="toolbar"
        aria-label="Project"
        data-full={full}
        data-folded={folded}
        // The line has no scrollbar, so a wheel that turns up and down moves it sideways.
        onWheel={(e) => {
          if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) e.currentTarget.scrollLeft += e.deltaY;
        }}
      >
        {stops.map((stop, at) => (
          <span key={stop.key} className="dash-stop__cell">
            {at > 0 && <span className="dash-stop__joint" aria-hidden="true" />}
            <button
              type="button"
              className="dash-stop"
              data-stop={stop.key}
              data-current={stop.current || undefined}
              data-inline={stop.inline || undefined}
              data-feature={stop.marks ? "true" : undefined}
              aria-current={isShown(stop) || undefined}
              aria-label={stop.spoken}
              aria-haspopup={stop.choices ? "menu" : undefined}
              tabIndex={stop.key === tabStop ? 0 : -1}
              onMouseEnter={(e) => show(stop.key, e.currentTarget)}
              onFocus={(e) => {
                setEntry(stop.key);
                show(stop.key, e.currentTarget);
              }}
              onBlur={(e) => {
                if (!root.current?.contains(e.relatedTarget as Node | null)) hide();
              }}
              onClick={(e) => {
                if (stop.choices) {
                  show(stop.key, e.currentTarget);
                  setChoosing((held) => (held === stop.key ? null : stop.key));
                } else if (stop.target) {
                  hide();
                  onOpen(stop.target);
                }
              }}
            >
              {stop.marks ? (
                <span className="dash-stop__marks">
                  {stop.marks.map((mark) => (
                    <Mark key={mark.id} kind={mark.kind} />
                  ))}
                </span>
              ) : (
                <b className={stop.pill ? "dash-stop__pill" : "dash-stop__name"}>{stop.label}</b>
              )}
              {stop.meter && <Bar meter={stop.meter} />}
              <span className="dash-stop__words">
                {stop.marks && stop.label && <span className="dash-stop__label">{stop.label}</span>}
                {stop.word && <small data-tone={stop.tone}>{stop.word}</small>}
              </span>
            </button>
          </span>
        ))}
      </div>
      {open && (
        <div ref={tip} className="dash-tip" role={choosing ? undefined : "tooltip"} data-testid="line-details">
          {choosing && open.choices ? (
            <div role="menu" aria-label={typeof open.label === "string" ? open.label : "Open"}>
              {open.choices.map((choice) => (
                <button
                  key={choice.label}
                  type="button"
                  role="menuitem"
                  className="menu-item"
                  onClick={() => {
                    hide();
                    onOpen(choice.target);
                  }}
                >
                  {choice.label}
                </button>
              ))}
            </div>
          ) : (
            open.details
          )}
        </div>
      )}
    </div>
  );
}
