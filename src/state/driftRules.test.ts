import { describe, expect, it } from "vitest";

import type { DriftDifference, DriftKind } from "../types";
import { checkOf, differenceOf } from "../test/drift";
import { positionOf, settle, stepsOf, type DriftPlace } from "./driftRules";

const old = (id: string, over: Partial<DriftDifference> = {}) => differenceOf(id, "old_text", over);
const miss = (id: string) => differenceOf(id, "missing_work");
const call = (id: string, over: Partial<DriftDifference> = {}) => differenceOf(id, "your_call", over);
const decided = { state: "decided" } as const;
const many = (n: number) => Array.from({ length: n }, (_, i) => old(`o${i + 1}`));
const ids = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => `o${from + i}`);
const START: DriftPlace = { step: null, isChosen: false, shown: [], later: new Set() };

describe("what the page shows", () => {
  it.each<[string, DriftDifference[], Partial<DriftPlace>, DriftKind | null, string[]]>([
    ["DRV-FR-PFOO: it opens at the first step with an open difference", [old("a", decided), call("c"), miss("m")], {}, "missing_work", ["m"]],
    ["DRV-FR-SHCD: a step shows the first 10, in the order of the core", many(12), {}, "old_text", ids(1, 10)],
    ["DRV-FR-SHCD: after an act it shows the next ones", many(12).map((d, i) => (i < 10 ? { ...d, ...decided } : d)), { step: "old_text", shown: ids(1, 10) }, "old_text", ids(11, 12)],
    ["DRV-FR-CFBP: a difference that arrives fills the set at its end", many(3), { step: "old_text", shown: ["o2", "o1"] }, "old_text", ["o2", "o1", "o3"]],
    ["DRV-FR-QITE: a row that moved to Your call keeps its place", [old("a"), call("b"), old("c")], { step: "old_text", shown: ["a", "b", "c"] }, "old_text", ["a", "b", "c"]],
    ["DRF-FR-JBVR: what is left for later is not asked again", [miss("m"), miss("n")], { step: "missing_work", shown: ["m", "n"], later: new Set(["m"]) }, "missing_work", ["n"]],
    ["DRV-FR-PFOO: a finished step gives way to the next one", [old("a", decided), call("c")], { step: "old_text", shown: ["a"] }, "your_call", ["c"]],
    ["DRV-FR-PFOO: a step before it is asked after the last one", [old("a"), call("c", decided)], { step: "your_call", shown: ["c"] }, "old_text", ["a"]],
    ["DRV-FR-PFOO: a step that the author opened stays with nothing in it", [old("a", decided), call("c")], { step: "old_text", isChosen: true }, "old_text", []],
    ["DRV-FR-JBEV: Your call shows one difference", [call("c"), call("d")], {}, "your_call", ["c"]],
    ["DRV-FR-AOIG: small corrections come after Your call", [differenceOf("s", "small"), call("c")], {}, "your_call", ["c"]],
    ["DRV-FR-AOIG: and they show as a set, and not one by one", [differenceOf("s", "small"), differenceOf("t", "small"), call("c", decided)], { step: "your_call", shown: ["c"] }, "small", ["s", "t"]],
    ["DRV-FR-PZRR: a missing test stands in Missing work", [miss("m"), differenceOf("t", "missing_test")], {}, "missing_work", ["m", "t"]],
    ["at the end the last step stays", [old("a", decided), call("c", decided)], { step: "your_call", shown: ["c"] }, "your_call", []],
    ["a check with no difference has no step", [], {}, null, []],
  ])("%s", (_name, differences, place, step, shown) => {
    expect(settle(checkOf(differences), { ...START, ...place })).toMatchObject({ step, shown });
  });

  it("DRV-FR-PFOO: a step with no difference in the check is not shown", () => {
    expect(stepsOf(checkOf([old("a", decided), call("c")]))).toEqual(["old_text", "your_call"]);
  });

  it("DRV-FR-JBEV: the position counts what is answered and what is left for later", () => {
    const check = checkOf([call("a", decided), call("b"), call("c"), call("d")]);
    expect(positionOf(check, "c", new Set(["b"]))).toEqual({ at: 3, of: 4 });
  });
});
