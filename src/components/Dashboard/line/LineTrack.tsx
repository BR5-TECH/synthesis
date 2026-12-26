/**
 * The stops and the marks of the project line (`PRL-project-line.md`
 * PRL-FR-FZXI to PRL-FR-CFOE, PRL-FR-UTNW). One set of details stands under the
 * track for the stop that has the pointer or the focus: the track can scroll
 * sideways, and details inside it would be cut.
 */
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";

import type { SideThing } from "../../../state/dashboardView";
import { sameThing } from "../../../state/dashboardView";
import {
  dueWords,
  gapWords,
  needsWords,
  type LineFeature,
  type LineMilestone,
  type ProjectLineModel,
  type TaskMark,
} from "./projectLineModel";

/** What activating a stop asks for. */
export type LineTarget = { kind: "side"; thing: SideThing } | { kind: "hld"; path: string; gaps: boolean };

interface Stop {
  key: string;
  label: ReactNode;
  /** The small word under the stop in the full form. */
  word: ReactNode;
  tone?: string;
  marks?: readonly TaskMark[];
  current?: boolean;
  /** The whole stop in words, for a reader that does not see it. */
  spoken: string;
  details: ReactNode;
  target: LineTarget | null;
  /** PRL-FR-IZUO: several HLD files give a choice. */
  choices?: readonly { label: string; target: LineTarget }[];
}

export function Mark({ kind }: { kind: TaskMark["kind"] }) {
  return <i className="dash-mark" data-kind={kind} aria-hidden="true" />;
}

function FeatureDetails({ feature }: { feature: LineFeature }) {
  return (
    <>
      <div className="dash-tip__title">{feature.name}</div>
      <div className="dash-tip__fact">
        {feature.outside
          ? "Delivered outside the Factory"
          : feature.kind === "hld_feature"
            ? "In the HLD, not planned yet"
            : feature.marks.length === 0
              ? "No change request yet"
              : `${feature.merged} of ${feature.marks.length} merged`}
      </div>
      {feature.gap === "changed" && <div className="dash-tip__fact">The HLD text changed after the plan</div>}
      {feature.coverageOld && <div className="dash-tip__fact">Task coverage is old</div>}
      {!feature.outside && feature.marks.length > 0 && (
        <ul className="dash-tip__tasks">
          {feature.marks.map((mark) => (
            <li key={mark.id}>
              <Mark kind={mark.kind} />
              <span>{mark.name}</span>
              <em>{mark.next}</em>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

const milestoneFacts = (m: LineMilestone): string =>
  [
    m.total > 0 ? `${m.merged} of ${m.total} merged` : `${m.features.length} ${m.features.length === 1 ? "feature" : "features"}`,
    m.due ? `due ${dueWords(m.due, true)}` : "no date yet",
    m.release ? `release ${m.release}` : null,
  ]
    .filter(Boolean)
    .join(", ");

const featureSpoken = (f: LineFeature): string =>
  f.marks.length > 0 && !f.outside
    ? `${f.name}, ${f.words}: ${f.marks.map((m) => `${m.name} ${m.next}`).join(", ")}`
    : `${f.name}, ${f.outside ? "delivered outside the Factory" : f.words}`;

function stopsOf(model: ProjectLineModel, agent: string, readAt: string | null): Stop[] {
  const stops: Stop[] = [];
  const files = model.hld.files;
  const gaps = gapWords(model.hld);
  const featuresWord = `${model.hld.features} ${model.hld.features === 1 ? "feature" : "features"}`;
  const nameOfFile = (path: string) => path.split("/").pop() ?? path;
  stops.push({
    key: "hld",
    label: "HLD",
    word: files.length === 0 ? `write it with ${agent}` : featuresWord,
    spoken: files.length === 0 ? `HLD, not written yet` : `HLD, ${featuresWord}${gaps ? `, ${gaps}` : ""}`,
    details: (
      <>
        <div className="dash-tip__title">HLD</div>
        <div className="dash-tip__fact">
          {files.length === 0 ? "The high-level design is not written yet" : `${featuresWord} in ${files.map(nameOfFile).join(", ")}`}
        </div>
        {gaps && <div className="dash-tip__fact">{gaps}</div>}
      </>
    ),
    target: files.length === 1 ? { kind: "hld", path: files[0], gaps: false } : null,
    choices:
      files.length > 1
        ? files.map((path) => ({ label: nameOfFile(path), target: { kind: "hld" as const, path, gaps: false } }))
        : undefined,
  });

  const feature = (f: LineFeature, names: boolean): Stop => ({
    key: f.id,
    label: names ? f.name : null,
    word: names ? f.words : null,
    tone: f.tone,
    marks: f.marks.length > 0 ? f.marks : [{ id: f.id, itemId: null, name: f.name, kind: "none", next: f.words }],
    spoken: featureSpoken(f),
    details: <FeatureDetails feature={f} />,
    target:
      f.kind === "feature"
        ? { kind: "side", thing: { kind: "feature", itemId: f.id } }
        : f.kind === "hld_feature" && files.length > 0
          ? { kind: "hld", path: files[0], gaps: true }
          : null,
  });
  const milestone = (m: LineMilestone): Stop => ({
    key: m.id,
    label: m.name,
    word: m.due ? `due ${dueWords(m.due)}` : "no date",
    current: m.current,
    spoken: `${m.name}, ${milestoneFacts(m)}`,
    details: (
      <>
        <div className="dash-tip__title">{m.name}</div>
        <div className="dash-tip__fact">{milestoneFacts(m)}</div>
        {readAt && <div className="dash-tip__fact">The plan was read {readAt}</div>}
      </>
    ),
    target: { kind: "side", thing: { kind: "milestone", itemId: m.id } },
  });

  if (model.done.length === 1) stops.push(milestone(model.done[0]));
  else if (model.done.length > 1) {
    const merged = model.done.reduce((n, m) => n + m.merged, 0);
    stops.push({
      key: "done",
      label: `${model.done.length} finished`,
      word: `${merged} merged`,
      spoken: `${model.done.length} finished milestones: ${model.done.map((m) => m.name).join(", ")}`,
      details: (
        <>
          <div className="dash-tip__title">{model.done.length} finished milestones</div>
          <ul className="dash-tip__tasks">
            {model.done.map((m) => (
              <li key={m.id}>
                <Mark kind="merged" />
                <span>{m.name}</span>
                <em>{m.due ? dueWords(m.due, true) : ""}</em>
              </li>
            ))}
          </ul>
        </>
      ),
      target: null,
      choices: model.done.map((m) => ({
        label: m.name,
        target: { kind: "side" as const, thing: { kind: "milestone" as const, itemId: m.id } },
      })),
    });
  }
  for (const m of model.milestones) {
    stops.push(milestone(m));
    for (const f of m.features) {
      const stop = feature(f, m.current);
      if (f.kind === "other") stop.target = { kind: "side", thing: { kind: "milestone", itemId: m.id } };
      stops.push(stop);
    }
  }
  if (model.milestones.length === 0 && model.done.length === 0 && files.length === 0) {
    stops.push({
      key: "plan",
      label: "Plan",
      word: "comes after the HLD",
      spoken: "Plan, comes after the HLD",
      details: (
        <>
          <div className="dash-tip__title">Plan</div>
          <div className="dash-tip__fact">Comes after the HLD</div>
        </>
      ),
      target: null,
    });
  }
  model.loose.forEach((f) => stops.push(feature(f, model.milestones.length === 0 && model.loose.length <= 8)));
  return stops;
}

export function LineTrack({
  model,
  full,
  agent,
  readAt,
  shown,
  onOpen,
}: {
  model: ProjectLineModel;
  /** PRL-FR-YOOZ: the full form, with names, words, and dates. */
  full: boolean;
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
  // PRL-FR-LNNO: the names that do not fit go, and those that need somebody stay.
  const [tight, setTight] = useState(false);
  const stops = stopsOf(model, agent, readAt);
  const keep = new Set(
    [...model.milestones.flatMap((m) => m.features), ...model.loose].filter(needsWords).map((f) => f.id),
  );
  const key = stops.map((s) => `${s.key}:${typeof s.word === "string" ? s.word : ""}`).join("|");

  const measure = useCallback(() => {
    const el = track.current;
    if (!el) return;
    el.dataset.tight = "false";
    const over = el.scrollWidth > el.clientWidth + 1;
    el.dataset.tight = over ? "true" : "false";
    setTight(over);
  }, []);
  useLayoutEffect(() => {
    if (!full) return;
    measure();
    if (typeof ResizeObserver === "undefined" || !track.current) return;
    const observer = new ResizeObserver(measure);
    observer.observe(track.current);
    return () => observer.disconnect();
  }, [full, key, measure]);

  // PRL-FR-LNNO: the current milestone is in view first.
  const currentKey = model.milestones.find((m) => m.current)?.id ?? null;
  useEffect(() => {
    const el = track.current;
    if (!el || !currentKey || el.scrollWidth <= el.clientWidth) return;
    const stop = el.querySelector<HTMLElement>(`[data-stop="${CSS.escape(currentKey)}"]`);
    if (stop) el.scrollLeft = Math.max(0, stop.offsetLeft - 80);
  }, [currentKey, full, tight]);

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
      : stop.target?.kind === "side" && !stop.key.startsWith("other:") && sameThing(stop.target.thing, shown);
  const tabStop = entry && stops.some((s) => s.key === entry) ? entry : (currentKey ?? stops[0]?.key);
  const open = stops.find((s) => s.key === near?.key);

  return (
    <div className="dash-track" ref={root} onKeyDown={onKeyDown} onMouseLeave={hide}>
      <div ref={track} className="dash-track__row" role="toolbar" aria-label="Project" data-full={full} data-tight={tight}>
        {stops.map((stop, at) => (
          <span key={stop.key} className="dash-stop__cell">
            {at > 0 && <span className="dash-stop__joint" aria-hidden="true" />}
            <button
              type="button"
              className="dash-stop"
              data-stop={stop.key}
              data-current={stop.current || undefined}
              data-keep={keep.has(stop.key) || undefined}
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
                <b className="dash-stop__name">{stop.label}</b>
              )}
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
