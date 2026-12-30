import { describe, expect, it } from "vitest";

import { factoryState, item } from "../../../test/factoryFixtures";
import { createMilestoneRow, createRow, modifyRow, proposal, taskRow, ticketRef } from "../../../test/mapPlanFixtures";
import type { FactoryState, GoPreview, MapPlanRow, NewTaskFields, OrderRef } from "../../../types";
import { actOf, actSentence, canLeaveOut, countsOf, headOf, isDecided, leaveOutKeys, partsOf, partState, resultOf, takeBackKeys, whenOf } from "./proposalModel";

const kindOf = () => "feature" as const;
const task = (key: string, parentRow: string | null, after: OrderRef[] = [], over: Partial<MapPlanRow> = {}): MapPlanRow => {
  const row = taskRow(key, `Task ${key}`, "Text.", over);
  Object.assign(row.fields as NewTaskFields, parentRow ? { parentRow, after } : { item: { id: "f1", name: "Card capture", kind: "feature" }, after });
  return row;
};
const rejected = { state: "rejected" } as const;
/** A milestone with two features. The proposal names the tasks in the wrong order. */
const LARGE = proposal([
  task("b1", "b", [{ row: "a1" }]),
  createRow("b", "B", {}, { milestoneRow: "m" }),
  task("a2", "a", [{ row: "a1" }]),
  task("a1", "a"),
  createRow("a", "A", {}, { milestoneRow: "m" }),
  createMilestoneRow("m", "Phone", { description: "Away from the desk." }),
]);
const ONE = [createRow("f", "Model lists", {}, { body: "Lists.\n\nValue: new models.\n\n### S1 Refresh\n" }), task("t1", "f"), task("t2", "f", [{ row: "t1" }])];
const preview = (startsNow: string[]): GoPreview => ({ startsNow, overlaps: [] }) as unknown as GoPreview;

describe("the parts", () => {
  it("DPR-FR-SEAJ: a milestone comes first, then each feature after the ones that it waits for, with its tasks in the order of the work", () => {
    expect(partsOf(LARGE).map((p) => p.key)).toEqual(["m", "a", "a1", "a2", "b", "b1"]);
  });

  it("DPR-FR-HWSE: one thing gives its name to the work, and several things do not", () => {
    expect(headOf(LARGE, kindOf)).toEqual({ what: "New milestone", name: "Phone", line: "Away from the desk." });
    expect(headOf(proposal(ONE), kindOf)).toEqual({ what: "New feature", name: "Model lists", line: "New models." });
    expect(headOf(proposal([modifyRow("x", 1, "X", [{ field: "body", before: "a", after: "b" }])]), kindOf).line).toBe("Changes the text.");
    expect(headOf(proposal([...ONE, modifyRow("x", 1, "X", [])]), kindOf).what).toBeNull();
    expect(countsOf(proposal([...ONE, modifyRow("x", 1, "X", [])]), kindOf)).toBe("new feature, 2 tasks, 1 other change");
    expect(countsOf(proposal([...ONE, taskRow("o1", "Fix it", "Text.")]), kindOf)).toBe("new feature, 3 tasks");
  });

  it("DPR-FR-HWSE: a ticket is existing work, also with a Type that the plan does not know", () => {
    const ticket = createRow("f", "Export hangs", {}, { ticket: ticketRef() });
    expect(headOf(proposal([ticket, task("t1", "f")]), () => "defect")).toMatchObject({ what: "Existing defect", name: "Export hangs" });
    expect(countsOf(proposal([ticket, task("t1", "f")]), () => "task")).toBe("existing task, 1 task");
    expect(headOf(proposal([ticket]), () => null).what).toBe("Existing ticket");
  });

  it("DPR-FR-UVNO: a task names the one before it by its number, and by its name in another feature", () => {
    const parts = partsOf(LARGE);
    const when = (key: string) => whenOf(parts.find((p) => p.key === key)!, parts);
    expect([when("a1"), when("a2"), when("b1")]).toEqual(["starts at once", "after task 1", "after Task a1"]);
  });
});

describe("Leave out", () => {
  it.each([
    ["a task", "t1", ["t1", "t2"]],
    ["the last task", "t2", ["t2"]],
    ["a feature", "f", ["f", "t1", "t2"]],
  ])("DPR-FR-XRAV: %s takes what belongs to it and what waits for it", (_, key, keys) => {
    expect(leaveOutKeys(proposal(ONE), key)).toEqual(keys);
  });

  it.each([
    ["a task that others wait for, in a feature", ONE, "t1", true],
    ["the feature of the only package", ONE, "f", false],
    ["a loose task that takes the only other one with it", [task("x", null), task("y", null, [{ row: "x" }])], "x", false],
    ["a milestone", LARGE.rows, "m", false],
  ])("DPR-FR-XRAV: %s", (_, rows, key, allowed) => {
    const p = proposal(rows);
    expect(canLeaveOut(p, partsOf(p).find((part) => part.key === key)!)).toBe(allowed);
  });

  it("DPR-FR-XRAV: a part comes back with what it waits for", () => {
    const out = proposal(ONE.map((r) => ({ ...r, ...rejected }) as MapPlanRow));
    expect(takeBackKeys(out, "t2")).toEqual(["f", "t1", "t2"]);
    expect(takeBackKeys(proposal([ONE[0], { ...ONE[1], ...rejected } as MapPlanRow, ONE[2]]), "t1")).toEqual(["t1"]);
  });
});

describe("the primary act", () => {
  const approved = factoryState({ items: [item("issue-7", "task", { approval: "approved" })] });
  const change = modifyRow("c", 7, "X", [{ field: "body", before: "a", after: "b" }]);
  const paused = factoryState({ paused: { by: "author", at: "", reason: null } as unknown as FactoryState["paused"] });
  const first = " adds the feature and 2 tasks to the plan, approves them, and starts task 1.";
  it.each([
    ["a package", ONE, null, "go", first],
    ["a milestone with two features", LARGE.rows, null, "go", " adds 1 milestone, 2 features and 3 tasks to the plan, approves them, and starts 1 task.", ["a1"]],
    ["a package with a part left out", [ONE[0], ONE[1], { ...ONE[2], ...rejected } as MapPlanRow], null, "go", " adds the feature and 1 task to the plan, approves them, and starts task 1. You left out task 2."],
    ["a package while runs are paused", ONE, paused, "go", " adds the feature and 2 tasks to the plan and approves them. New runs are paused, so nothing starts until you resume."],
    ["a package with another change", [...ONE, change], null, "go", `${first} It also applies 1 other change.`],
    ["a new task of a feature of the plan", [task("t1", null)], null, "go", " adds 1 task to the plan, approves it, and starts 1 task.", []],
    ["a new task that waits for another one", [task("n", null, [{ id: "t9", name: "Other" } as never])], null, "go", " adds 1 task to the plan and approves it.", []],
    ["a new task of a feature that is not approved", [task("t1", null)], factoryState({ items: [item("f1", "feature", { approval: "proposed" })] }), "go", " adds 1 task to the plan and approves it. No task of Card capture starts before you approve that feature.", []],
    ["a feature with no task", [createRow("f", "F")], null, "accept", " adds 1 item to the plan. Nothing starts before you approve it."],
    ["a change of an item that is not approved", [change], null, "accept", " applies 1 change to the plan."],
    ["two tasks of their own", [taskRow("o1", "Fix it", "Text."), taskRow("o2", "Test it", "Text.")], null, "accept", " adds 2 tasks to the project."],
    ["a task of its own with a change", [taskRow("o1", "Fix it", "Text."), change], null, "accept", " applies 2 changes to the plan."],
    ["a change of an approved item", [change], approved, "accept_and_approve", " changes 1 thing of the plan. The approval of 1 item ends with it, so you approve again."],
  ])("DPR-FR-YBQI, DPR-FR-AZKO, DPR-FR-ESGD, DPR-FR-PCHJ: %s", (_, rows, state, act, words, starts: string[] = ["t1"]) => {
    const p = proposal(rows as MapPlanRow[]);
    expect(actOf(p, state as FactoryState | null)).toBe(act);
    expect(actSentence(act as never, p, act === "go" ? [preview(starts)] : [], state as FactoryState | null, kindOf)).toBe(words);
  });

  it("DPR-FR-LWFN: a decided proposal whose task is not in the plan still has an act, and one that is done has none", () => {
    const made = proposal([{ ...task("t1", null), state: "accepted", result: { draftId: "d-9" } } as MapPlanRow]);
    const out = factoryState({ unpublished: [{ featureId: "f1", taskId: "d-9", after: [], itemId: null }] });
    expect(actOf(made, out)).toBe("unpublished");
    expect(actOf(made, factoryState({ unpublished: [] }))).toBe("none");
    expect(partState(partsOf(made)[0], made, out)?.words).toBe("not in the plan yet");
  });
});

describe("the line of a decided proposal", () => {
  const done = (key: string, taskId: string) => ({ ...task(key, null), state: "accepted", result: { draftId: taskId } }) as MapPlanRow;
  const items = (...of: Parameters<typeof item>[2][]) =>
    factoryState({ unpublished: [], items: of.map((extra, i) => item(`i${i + 1}`, "task", { taskText: { kind: "task", taskId: `d-${i + 1}` }, ...extra })) });
  it.each([
    ["approved work", items({ approval: "approved", status: "running" }, { approval: "approved", status: "waiting" }), { word: "Go", text: "2 tasks approved, 1 in work" }],
    ["work in the plan alone", items({ approval: "proposed" }, { approval: "proposed" }), { word: "Accepted", text: "2 tasks in the plan" }],
    ["finished work", items({ approval: "approved", status: "merged" }, { approval: "approved", status: "ready" }), { word: "Go", text: "1 of 2 tasks merged" }],
  ])("DPR-FR-OTYM: %s", (_, state, line) => {
    expect(resultOf(proposal([done("a", "d-1"), done("b", "d-2")]), state)).toMatchObject(line);
  });

  it("DPR-FR-OTYM: a part that failed for good keeps the card open", () => {
    const failed = proposal([{ ...ONE[0], state: "failed", error: { code: "gone", message: "It is gone.", retryable: false } } as MapPlanRow]);
    expect(actOf(failed, null)).toBe("none");
    expect(isDecided(failed, "none")).toBe(false);
  });

  it("DPR-FR-OTYM: a proposal with nothing accepted is rejected", () => {
    expect(resultOf(proposal([{ ...ONE[0], ...rejected } as MapPlanRow]), null).word).toBe("Rejected");
  });
});
