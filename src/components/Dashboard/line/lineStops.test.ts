/** The folded form of the project line (`PRL-project-line.md`). */
import { describe, expect, it } from "vitest";

import { FOLD_NAMES, foldedStopsOf, namedFeatures, stopsOf } from "./lineStops";
import type { LineFeature, LineMilestone, MarkKind, ProjectLineModel } from "./projectLineModel";

const feature = (id: string, tone: MarkKind): LineFeature => ({
  id,
  kind: "feature",
  name: id,
  marks: [{ id: `t-${id}`, itemId: `t-${id}`, name: `t-${id}`, kind: tone, next: "" }],
  merged: tone === "merged" ? 1 : 0,
  words: tone,
  tone,
  outside: false,
  gap: null,
  coverageOld: false,
});

const milestone = (id: string, current: boolean, features: LineFeature[] = []): LineMilestone => ({
  id,
  name: id,
  due: current ? "2027-03-31" : null,
  release: null,
  current,
  merged: features.filter((f) => f.tone === "merged").length,
  total: features.length,
  features,
});

const current = [
  feature("run-1", "agent"),
  feature("merged-1", "merged"),
  feature("you-1", "you"),
  feature("run-2", "agent"),
  feature("fail-1", "failed"),
  feature("waits-1", "waits"),
  feature("run-3", "agent"),
  feature("you-2", "you"),
];

const model: ProjectLineModel = {
  empty: false,
  hld: { files: ["docs/HLD.md"], features: 12, unplanned: 2, changed: 0 },
  done: [milestone("d1", false, [feature("old", "merged")]), milestone("d2", false)],
  milestones: [milestone("Beta", true, current), milestone("GA", false), milestone("v2", false), milestone("v3", false), milestone("v4", false)],
  loose: [feature("h1", "none"), feature("h2", "none")].map((f) => ({ ...f, kind: "hld_feature" as const, marks: [] })),
};

const shown = (full: boolean) => foldedStopsOf(model, "Gerald", null, full).map((s) => [s.key, s.label ?? s.word]);

describe("the folded line", () => {
  it("PRL-FR-GEQS: at most four features are named, failed first, then with the author, then running, in plan order", () => {
    expect(namedFeatures(current).map((f) => f.id)).toEqual(["run-1", "you-1", "fail-1", "you-2"]);
    expect(namedFeatures([feature("m", "merged"), feature("w", "waits")])).toEqual([]);
  });

  it("PRL-FR-GEQS, PRL-FR-XAQS: the full form folds the finished, the other features, and the later milestones into counts", () => {
    expect(shown(true)).toEqual([
      ["hld", "HLD"],
      ["fold:done", "✓ 2 finished"],
      ["Beta", "Beta"],
      ["run-1", "run-1"],
      ["you-1", "you-1"],
      ["fail-1", "fail-1"],
      ["you-2", "you-2"],
      ["fold:more", "+ 4 more"],
      ["GA", "GA"],
      ["v2", "v2"],
      ["fold:later", "2 later"],
      ["fold:unplanned", "+ 2 not planned"],
    ]);
  });

  it("PRL-FR-GEQS: a line that still does not fit names fewer later milestones, then fewer features, down to none", () => {
    const named = FOLD_NAMES.map((names) => {
      const stops = foldedStopsOf(model, "Gerald", null, true, names);
      const word = (key: string) => stops.find((s) => s.key === key)?.label;
      return [
        stops.filter((s) => current.some((f) => f.id === s.key)).length,
        stops.filter((s) => ["GA", "v2", "v3", "v4"].includes(s.key)).length,
        word("fold:more"),
        word("fold:later"),
      ];
    });
    expect(named).toEqual([
      [4, 2, "+ 4 more", "2 later"],
      [4, 1, "+ 4 more", "3 later"],
      [4, 0, "+ 4 more", "4 later"],
      [3, 0, "+ 5 more", "4 later"],
      [2, 0, "+ 6 more", "4 later"],
      [1, 0, "+ 7 more", "4 later"],
      [0, 0, "+ 8 more", "4 later"],
    ]);
  });

  it("PRL-FR-WOVB: the thin form names no feature, and counts those that need the author and those that run", () => {
    expect(shown(false)).toEqual([
      ["hld", "HLD"],
      ["fold:done", "✓ 2"],
      ["Beta", "Beta"],
      ["fold:you", "3"],
      ["fold:agent", "3"],
      ["fold:later", "4 later"],
    ]);
  });

  it("PRL-FR-HIZV: the current milestone has a bar, its count with the due date, and the counts in its spoken name", () => {
    const beta = foldedStopsOf(model, "Gerald", null, true)[2];
    expect(beta.meter).toEqual({ merged: 1, you: 2, agent: 3, failed: 1, total: 8 });
    expect(beta.word).toBe("1 of 8 · due 31 Mar");
    expect(beta.spoken).toBe("Beta, 1 of 8 merged, 2 with you, 3 with agents, 1 failed, due 31 Mar 2027");
  });

  it("PRL-FR-BKME, PRL-FR-LNNO: each folded count opens all features, in both forms, and the whole line has none", () => {
    const all = { kind: "side", thing: { kind: "features" } };
    const counts = (full: boolean) => foldedStopsOf(model, "Gerald", null, full).filter((s) => s.key.startsWith("fold:"));
    expect(counts(true).map((s) => [s.key, s.target])).toEqual(
      ["fold:done", "fold:more", "fold:later", "fold:unplanned"].map((key) => [key, all]),
    );
    expect(counts(false).map((s) => [s.key, s.target])).toEqual(
      ["fold:done", "fold:you", "fold:agent", "fold:later"].map((key) => [key, all]),
    );
    expect(stopsOf(model, "Gerald", null).filter((s) => s.key.startsWith("fold:"))).toEqual([]);
  });

  it("PRL-FR-GEQS: the finished milestones state their merged tasks, and each later milestone its count", () => {
    const later = milestone("GA", false, [feature("a", "merged"), feature("b", "none")]);
    const stops = foldedStopsOf({ ...model, milestones: [model.milestones[0], later] }, "Gerald", null, true);
    expect(stops.find((s) => s.key === "fold:done")?.word).toBe("1 merged");
    expect(stops.find((s) => s.key === "GA")?.word).toBe("1 of 2");
  });
});
