/**
 * The stops of the project line (`PRL-project-line.md` PRL-FR-FZXI to
 * PRL-FR-CFOE), in the whole form and in the folded one (PRL-FR-GEQS).
 */
import type { ReactNode } from "react";

import type { SideThing } from "../../../state/dashboardView";
import {
  dueWords,
  gapWords,
  type LineFeature,
  type LineMilestone,
  type ProjectLineModel,
  type TaskMark,
} from "./projectLineModel";

/** What activating a stop asks for. */
export type LineTarget = { kind: "side"; thing: SideThing } | { kind: "hld"; path: string; gaps: boolean };

/** PRL-FR-HIZV: the tasks of one milestone by the state of their mark. */
export interface Meter {
  merged: number;
  you: number;
  agent: number;
  failed: number;
  total: number;
}

export interface Stop {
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
  /** PRL-FR-GEQS: a count that stands for folded stops, drawn as a pill. */
  pill?: boolean;
  /** PRL-FR-HIZV: the progress bar of the current milestone. */
  meter?: Meter;
  /** PRL-FR-WOVB: the word stands beside the stop, also in the thin form. */
  inline?: boolean;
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
              ? "No task yet"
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

function hldStop(model: ProjectLineModel, agent: string): Stop {
  const files = model.hld.files;
  const gaps = gapWords(model.hld);
  const featuresWord = `${model.hld.features} ${model.hld.features === 1 ? "feature" : "features"}`;
  const nameOfFile = (path: string) => path.split("/").pop() ?? path;
  return {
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
  };
}

function featureStop(f: LineFeature, names: boolean, files: readonly string[]): Stop {
  return {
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
  };
}

function milestoneStop(m: LineMilestone, readAt: string | null): Stop {
  return {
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
  };
}

export function stopsOf(model: ProjectLineModel, agent: string, readAt: string | null): Stop[] {
  const files = model.hld.files;
  const stops: Stop[] = [hldStop(model, agent)];
  const feature = (f: LineFeature, names: boolean) => featureStop(f, names, files);
  const milestone = (m: LineMilestone) => milestoneStop(m, readAt);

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

/** PRL-FR-BKME: what a folded count opens. */
const ALL: LineTarget = { kind: "side", thing: { kind: "features" } };

/** PRL-FR-GEQS: a count that stands for the stops that the line does not name. */
const foldStop = (key: string, label: string | null, word: string | null, spoken: string): Stop => ({
  key: `fold:${key}`,
  label,
  word,
  spoken,
  pill: true,
  details: (
    <>
      <div className="dash-tip__title">{spoken}</div>
      <div className="dash-tip__fact">Opens all features</div>
    </>
  ),
  target: ALL,
});

/** PRL-FR-GEQS: how many features and later milestones a folded line names, from the most to none. */
export const FOLD_NAMES = [
  { features: 4, later: 2 },
  { features: 4, later: 1 },
  { features: 4, later: 0 },
  { features: 3, later: 0 },
  { features: 2, later: 0 },
  { features: 1, later: 0 },
  { features: 0, later: 0 },
] as const;
export type FoldNames = (typeof FOLD_NAMES)[number];

/** PRL-FR-GEQS: at most `max` features that failed, are with the author, or run, chosen in that order and shown in plan order. */
export function namedFeatures(features: readonly LineFeature[], max = 4): LineFeature[] {
  const chosen = new Set(
    (["failed", "you", "agent"] as const).flatMap((tone) => features.filter((f) => f.tone === tone)).slice(0, max),
  );
  return features.filter((f) => chosen.has(f));
}

export function meterOf(milestone: LineMilestone): Meter {
  const marks = milestone.features.flatMap((f) => f.marks);
  const count = (kind: TaskMark["kind"]) => marks.filter((m) => m.kind === kind).length;
  return { merged: count("merged"), you: count("you"), agent: count("agent"), failed: count("failed"), total: marks.length };
}

const meterWords = (m: Meter): string =>
  [
    `${m.merged} of ${m.total} merged`,
    m.you > 0 ? `${m.you} with you` : null,
    m.agent > 0 ? `${m.agent} with agents` : null,
    m.failed > 0 ? `${m.failed} failed` : null,
  ]
    .filter(Boolean)
    .join(", ");

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** PRL-FR-GEQS to PRL-FR-XAQS: the stops of a line that does not fit, in the full form and in the thin one. */
export function foldedStopsOf(
  model: ProjectLineModel,
  agent: string,
  readAt: string | null,
  full: boolean,
  names: FoldNames = FOLD_NAMES[0],
): Stop[] {
  const files = model.hld.files;
  const stops: Stop[] = [hldStop(model, agent)];
  const done = model.done.length;
  if (done > 0) {
    const merged = model.done.reduce((n, m) => n + m.merged, 0);
    const words = `${plural(done, "finished milestone", "finished milestones")}, ${merged} merged`;
    stops.push(foldStop("done", full ? `✓ ${done} finished` : `✓ ${done}`, full ? `${merged} merged` : null, words));
  }
  // The milestones of the line start at the current one.
  const [current, ...later] = model.milestones;
  if (current) {
    const meter = meterOf(current);
    const count =
      meter.total === 0
        ? plural(current.features.length, "feature", "features")
        : full
          ? `${meter.merged} of ${meter.total}`
          : `${meter.merged}/${meter.total}`;
    const due = current.due ? `due ${dueWords(current.due)}` : "no date";
    stops.push({
      ...milestoneStop(current, readAt),
      word: full ? `${count} · ${due}` : count,
      meter,
      inline: !full,
      spoken: `${current.name}, ${meterWords(meter)}, ${current.due ? `due ${dueWords(current.due, true)}` : "no date yet"}`,
    });
    if (full) {
      const named = namedFeatures(current.features, names.features);
      for (const f of named) {
        const stop = featureStop(f, true, files);
        if (f.kind === "other") stop.target = { kind: "side", thing: { kind: "milestone", itemId: current.id } };
        stops.push(stop);
      }
      const rest = current.features.length - named.length;
      if (rest > 0) {
        const words = `${plural(rest, "more feature", "more features")} in ${current.name}`;
        stops.push(foldStop("more", `+ ${rest} more`, null, words));
      }
      for (const m of later.slice(0, names.later)) stops.push({ ...milestoneStop(m, readAt), word: `${m.merged} of ${m.total}` });
    } else {
      const counted = (tone: "you" | "agent", n: number, word: string, spoken: string) => {
        if (n === 0) return;
        stops.push({
          ...foldStop(tone, null, word, spoken),
          pill: false,
          inline: true,
          tone,
          marks: [{ id: tone, itemId: null, name: spoken, kind: tone, next: "" }],
        });
      };
      const you = current.features.filter((f) => f.tone === "you" || f.tone === "failed").length;
      const run = current.features.filter((f) => f.tone === "agent").length;
      counted("you", you, `${you}`, plural(you, "feature needs you", "features need you"));
      counted("agent", run, `${run}`, plural(run, "feature runs", "features run"));
    }
  }
  const hidden = full ? later.slice(names.later) : later;
  if (hidden.length > 0) {
    const words = `${plural(hidden.length, "later milestone", "later milestones")}: ${hidden.map((m) => m.name).join(", ")}`;
    stops.push(foldStop("later", `${hidden.length} later`, null, words));
  }
  const unplanned = model.loose.length;
  if (unplanned > 0 && (full || !current)) {
    stops.push(foldStop("unplanned", `+ ${unplanned} not planned`, null, `${plural(unplanned, "feature", "features")} of the HLD with no plan`));
  }
  return stops;
}
