/** The pure parts of a Go (`BTD-batch-decision.md`). */
import { describe, expect, it } from "vitest";

import { plan } from "../../../test/factoryFixtures";
import type { GoCreates, GoPreview } from "../../../types";
import { changedIds, goFeatures, goRows, goStarts, leftOutLines, seenOf, summaryLine, toggleRow } from "./goModel";

const creates = (id: string, after: string[] = []): GoCreates => ({ id, draftId: id, name: `Change ${id}`, featureId: "f1", after });
const PREVIEW: GoPreview = {
  scope: { kind: "feature", itemId: "f1" },
  planRevision: "r",
  seen: ["f1", "t1", "a", "b", "c"].map((id) => ({ id, fingerprint: `${id}-1` })),
  approves: ["f1", "a", "b", "c"],
  creates: [creates("a"), creates("b", ["a"]), creates("c", ["b"])],
  startsNow: ["t1", "a"],
  waits: [
    { id: "b", on: [{ kind: "item", id: "a", label: "Change a" }] },
    { id: "c", on: [{ kind: "external", id: null, label: "Token endpoint" }] },
  ],
  leftOut: [
    { id: "x", reason: "shelved" },
    { id: "y", reason: "no_change_request" },
    { id: "z", reason: "no_change_request" },
  ],
  overlaps: [],
  mergeRule: "ask",
  levelBefore: "step",
};
const features = goFeatures(PREVIEW, plan());
const rows = goRows(PREVIEW, plan(), features);
const none = new Set<string>();

describe("a Go", () => {
  it("BTD-FR-LYVK: the rows stand under their feature", () => {
    expect([...features]).toEqual(["f1"]);
    expect(rows.map((r) => [r.id, r.featureId])).toEqual([["t1", "f1"], ["a", "f1"], ["b", "f1"], ["c", "f1"]]);
  });

  it.each([
    ["clearing takes what waits for it", none, "a", ["a", "b", "c"]],
    ["clearing the last one takes nothing else", none, "c", ["c"]],
    ["selecting takes what it waits for", new Set(["a", "b", "c"]), "b", ["c"]],
  ])("BTD-FR-SKQS: %s", (_name, cleared, id, after) => {
    expect([...toggleRow(cleared, id, PREVIEW.creates)].sort()).toEqual(after);
  });

  it.each([
    [none, none, null, "Approves 1 feature and 3 change requests, creates 3 tasks, starts 2 now."],
    [none, none, 1, "Approves 1 feature and 3 change requests, creates 3 tasks, starts 1 now, starts 1 when a slot is free."],
    [new Set(["b", "c"]), none, null, "Approves 1 feature and 1 change request, creates 1 task, starts 2 now."],
    [new Set(["a", "b", "c"]), new Set(["t1"]), null, "Approves 1 feature."],
    [new Set(["t1", "a", "b", "c"]), none, null, "Nothing starts now."],
  ])("BTD-FR-UXFX, BTD-FR-MICJ, FOR-FR-LPUN: the summary counts what is not cleared, and says the same as the rows", (cleared, held, free, line) => {
    const starts = goStarts(PREVIEW, rows.filter((r) => !cleared.has(r.id)), held, free);
    expect(summaryLine(PREVIEW, seenOf(PREVIEW, rows, cleared, features), features, starts)).toBe(line);
  });

  it("BTD-FR-MICJ: when each row starts", () => {
    expect([...goStarts(PREVIEW, rows, none, 1).values()]).toEqual([
      "now",
      "when a slot is free",
      "after Change a merges",
      "after Token endpoint closes",
    ]);
    expect(goStarts(PREVIEW, rows, new Set(["t1"]), null).get("t1")).toBe("held");
    const own = { ...PREVIEW, waits: [{ id: "t1", on: [{ kind: "author" as const, id: null, label: "step" }] }] };
    expect(goStarts(own, rows, none, null).get("t1")).toBe("when you start it");
    const both = [{ kind: "item" as const, id: "a", label: "Change a" }, ...own.waits[0].on];
    expect(goStarts({ ...PREVIEW, waits: [{ id: "t1", on: both }] }, rows, none, null).get("t1")).toBe("after Change a merges, when you start it");
  });

  it("BTD-FR-HPYA: one line for each reason", () => {
    expect(leftOutLines(PREVIEW).map((l) => l.line)).toEqual(["1 on the shelf", "2 have no change request yet"]);
  });

  it("BTD-FR-FWGD: a new text and a new item are changes", () => {
    const after = [{ id: "a", fingerprint: "a-1" }, { id: "b", fingerprint: "b-2" }, { id: "n", fingerprint: "n-1" }];
    expect([...changedIds(PREVIEW.seen, after)]).toEqual(["b", "n"]);
  });
});
