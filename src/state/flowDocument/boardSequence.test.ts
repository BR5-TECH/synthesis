import { describe, expect, it } from "vitest";

import { item, plan } from "../../test/flowPlanFixtures";
import { boardSequence } from "./index";

const DOC = plan([
  item("t9", "task"),
  item("m2", "milestone", { due: "2027-06-01" }),
  item("m1", "milestone", { due: "2027-01-31" }),
  item("f1", "feature", { parentId: "m1" }),
  item("t1", "task", { parentId: "f1" }),
  item("t2", "task", { parentId: "m1" }),
  item("t3", "task", { parentId: "m2" }),
]);

describe("the order of the map (MIV-FR-HIHD)", () => {
  it.each([
    ["the milestones by due date, a group before its items, and No milestone last", {}, [], ["m1", "f1", "t1", "t2", "m2", "t3", "t9"]],
    ["the stored order of a stack", { t2: { position: { x: 0, y: 1 } }, f1: { position: { x: 0, y: 90 } } }, [], ["m1", "t2", "f1", "t1", "m2", "t3", "t9"]],
    ["a hidden group leaves its shown item in place", {}, ["f1", "t9"], ["m1", "t1", "t2", "m2", "t3"]],
  ])("MIV-FR-HIHD: %s", (_, items, left, expected) => {
    expect(boardSequence(DOC, { items }, (id) => (left as string[]).includes(id))).toEqual(expected);
  });
});
