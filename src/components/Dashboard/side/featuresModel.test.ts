/** The groups, filters, and search of all features (`AFT-all-features.md`). */
import { describe, expect, it } from "vitest";

import type { LineFeature, LineMilestone, MarkKind, ProjectLineModel } from "../line/projectLineModel";
import { featureGroups, shownGroups, type FeatureFilter } from "./featuresModel";

const feature = (name: string, ...kinds: MarkKind[]): LineFeature => ({
  id: name,
  kind: "feature",
  name,
  marks: kinds.map((kind, n) => ({ id: `${name}-${n}`, itemId: null, name, kind, next: "" })),
  merged: kinds.filter((k) => k === "merged").length,
  words: "",
  tone: kinds.includes("failed") ? "failed" : kinds.includes("you") ? "you" : kinds.every((k) => k === "merged") ? "merged" : "agent",
  outside: false,
  gap: null,
  coverageOld: false,
});
const milestone = (name: string, current: boolean, features: LineFeature[]): LineMilestone => ({
  id: name,
  name,
  due: null,
  release: null,
  current,
  merged: 0,
  total: 0,
  features,
});

const model: ProjectLineModel = {
  empty: false,
  hld: { files: [], features: 0, unplanned: 0, changed: 0 },
  done: [milestone("Alpha", false, [feature("Sign in", "merged")])],
  milestones: [
    milestone("Beta", true, [feature("Card capture", "you"), feature("Refunds", "agent"), feature("Ledger", "merged"), feature("Payouts", "failed")]),
    milestone("GA", false, [feature("Card vault", "agent")]),
  ],
  loose: [{ ...feature("Alerts"), kind: "hld_feature", tone: "none" }],
};

const shown = (filter: FeatureFilter, query = "") =>
  shownGroups(featureGroups(model), filter, query).map((g) => [g.name, g.shown.map((r) => r.feature.name), g.folded.length]);

describe("all features", () => {
  it("AFT-FR-DDWS, AFT-FR-NQHM: the milestones from the current one, then the finished ones, then the features with no plan", () => {
    expect(featureGroups(model).map((g) => [g.name, g.current])).toEqual([
      ["Beta", true],
      ["GA", false],
      ["Finished milestones", false],
      ["Not planned", false],
    ]);
  });

  it.each<[FeatureFilter, unknown]>([
    ["open", [["Beta", ["Card capture", "Refunds", "Payouts"], 1], ["GA", ["Card vault"], 0], ["Finished milestones", [], 1], ["Not planned", ["Alerts"], 0]]],
    ["you", [["Beta", ["Card capture", "Payouts"], 1]]],
    ["running", [["Beta", ["Refunds"], 1], ["GA", ["Card vault"], 0]]],
    ["all", [["Beta", ["Card capture", "Refunds", "Ledger", "Payouts"], 0], ["GA", ["Card vault"], 0], ["Finished milestones", ["Sign in"], 0], ["Not planned", ["Alerts"], 0]]],
  ])("AFT-FR-YJUE, AFT-FR-EOSI: the filter %s", (filter, expected) => {
    expect(shown(filter)).toEqual(expected);
  });

  it("AFT-FR-HMXZ: a search holds each feature with the text in its name, with no respect to case and to the filter", () => {
    expect(shown("you", " CARD ")).toEqual([["Beta", ["Card capture"], 0], ["GA", ["Card vault"], 0]]);
    expect(shown("open", "sign")).toEqual([["Finished milestones", ["Sign in"], 0]]);
    expect(shown("open", "zzz")).toEqual([]);
  });
});
