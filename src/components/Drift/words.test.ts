import { describe, expect, it } from "vitest";

import { checkOf, differenceOf, partOf } from "../../test/drift";
import type { DriftDecision, DriftDifference, DriftKind } from "../../types";
import { endOf } from "./end";
import { decisionWords, doneWords, notCheckedWords, partsWords, refusalWords, runningWords, titleOf, updateWords, workWords } from "./words";

const old = (id: string, over: Partial<DriftDifference> = {}) => differenceOf(id, "old_text", over);
const built = (over: Partial<DriftDifference["answers"]["built"]>) => {
  const { answers } = old("x");
  return { answers: { ...answers, built: { ...answers.built, ...over } } };
};
const edits = old("x").answers.built.edits;

describe("the words of the steps", () => {
  it.each<[DriftKind, number, string]>([
    ["old_text", 5, "You decided 5 things later than the HLD"],
    ["old_text", 1, "You decided 1 thing later than the HLD"],
    ["missing_work", 3, "The HLD promises 3 things that are not built"],
    ["missing_work", 1, "The HLD promises 1 thing that is not built"],
  ])("DRV-FR-SHCD: %s with %i open", (step, open, words) => {
    expect(titleOf(step, open)).toBe(words);
  });

  it.each<[string, Partial<DriftDifference>, string]>([
    ["one edit is not counted", {}, "You decided this in Pull requests."],
    ["several edits are", built({ edits: [...edits, ...edits] }), "You decided this in Pull requests. Changes 2 sentences."],
    ["a commit with no name", { decision: null }, ""],
  ])("DRV-FR-ZACW: %s", (_name, over, words) => {
    expect(decisionWords(old("a", over))).toBe(words);
  });

  it.each<[string, DriftDifference[], string, string]>([
    ["each edit counts", [old("a", built({ edits: [...edits, ...edits] })), old("b")], "Update the HLD in 3 places", ""],
    ["an answer that also makes work says so", [old("a"), old("b", built({ work: "Adapt it." }))], "Update the HLD in 2 places", "1 of them also makes work for the plan."],
    ["an answer with no edit promises none", [old("a", built({ edits: [], work: "Adapt it." }))], "Confirm 1 thing", "1 of them also makes work for the plan."],
  ])("DRV-FR-ZDSK: %s", (_name, rows, act, work) => {
    expect(updateWords(rows)).toBe(act);
    expect(workWords(rows)).toBe(work);
  });

  it.each<[DriftKind, DriftDecision[], string]>([
    ["old_text", ["built", "built"], "The HLD is updated in 2 places."],
    ["missing_work", ["design", "built", "later"], "1 to build, 1 to drop from the HLD, 1 for later."],
    ["your_call", ["built"], "You answered “Drop it”."],
    ["your_call", ["keep"], "Both stay."],
    ["your_call", ["later"], "Left for later."],
  ])("DRV-FR-APTU, DRV-FR-UKJH: %s answered with %j", (kind, answers, words) => {
    expect(doneWords(answers.map((answer, i) => ({ difference: differenceOf(`d${i}`, kind), answer })))).toBe(words);
  });

  it.each([
    ["proposal_pending", "Open the edits"],
    ["text_changed", "Open the HLD"],
    ["difference_changed", null],
    ["io", null],
  ])("DRV-FR-KMMA: the refusal %s offers %s", (code, act) => {
    const words = refusalWords({ code, message: "The disk is full.", answer: "built" });
    expect(words.act).toBe(act);
    expect(words.text === "The disk is full.").toBe(code === "io");
  });
});

describe("the words of the parts", () => {
  const waiting = { state: "waiting" } as const;
  it.each([
    ["it waits", "waiting", [], "The check waits for its turn."],
    ["the parts are not known", "running", [], "The agent divides the work into parts."],
    ["a part works", "running", [partOf("Merges"), partOf("Trust", waiting)], "Comparing Trust now, part 2 of 2"],
  ] as const)("DRV-FR-CFBP: %s", (_name, state, parts, words) => {
    expect(runningWords(checkOf([], { state }, [...parts]))).toBe(words);
  });

  it("DRV-FR-WSFY: each part and each thing that was not checked has a line with its cause", () => {
    const failed = (cause: string | null) => partOf("Trust", { state: "not_checked", cause });
    expect(
      notCheckedWords([partOf("Merges", { notChecked: [{ what: "the key", why: "It is not in the repository." }] }), failed("execution_timeout"), failed("drift_escalated"), failed("some_new_code"), partOf("Runs", waiting)]),
    ).toEqual([
      "Not checked in Merges: the key. It is not in the repository.",
      "Trust is not checked, because the turn reached its time limit.",
      "Trust is not checked, because the agent asked a question in place of an answer.",
      "Trust is not checked, because the agent gave no answer that can be used.",
    ]);
  });

  it("DRV-FR-TJEM: one line counts the parts that are checked and left", () => {
    const { summary } = checkOf([], {}, [partOf("A"), partOf("B", waiting), partOf("C", waiting)]);
    expect(partsWords(summary)).toBe("1 of 3 parts is checked, and 2 are left.");
  });
});

describe("the page with nothing to ask", () => {
  const idle = { step: "old_text" as const, isChosen: false, planning: "idle" as const, later: new Set<string>() };
  const done = old("a", { state: "decided" });
  it.each<[string, Parameters<typeof endOf>[0], Partial<Parameters<typeof endOf>[1]>, string]>([
    ["DRV-FR-ZFRP: each difference is decided", checkOf([done]), {}, "The HLD is true again for what was checked"],
    ["DRV-FR-ZFRP: nothing was found", checkOf([]), {}, "The HLD is true for what was checked"],
    ["DRV-FR-ZFRP: work is to plan", checkOf([old("a", { state: "to_plan" })]), {}, "Everything is decided"],
    ["DRV-FR-ZFRP: the proposal is there", checkOf([old("a", { state: "planned" })]), { planning: "proposed" }, "The HLD is true again for what was checked"],
    ["DRV-FR-ZFRP: the agent plans", checkOf([old("a", { state: "planned" })]), { planning: "asked" }, "Gerald plans the work"],
    ["DRF-FR-CWCD: the turn made no proposal", checkOf([old("a", { state: "to_plan" })]), { planning: "failed" }, "The work has no plan yet"],
    ["DRV-FR-VPAJ: something waits for later", checkOf([old("a"), old("b")]), { later: new Set(["a", "b"]) }, "You left 2 for later"],
    ["DRV-FR-CFBP: the check goes on", checkOf([done], { state: "running" }), {}, "Nothing waits for you now"],
    ["DRV-FR-PFOO: the author opened a finished step", checkOf([done, differenceOf("c", "your_call")]), { isChosen: true }, "Nothing is open here"],
    ["DRV-FR-WSFY: no part was compared", checkOf([], { state: "failed" }, [partOf("A", { state: "not_checked" })]), {}, "The check compared nothing"],
  ])("%s", (_name, check, view, title) => {
    expect(endOf(check, { ...idle, ...view }, "Gerald", true).title).toBe(title);
  });
});
