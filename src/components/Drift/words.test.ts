import { describe, expect, it } from "vitest";

import { checkOf, differenceOf, partOf } from "../../test/drift";
import type { DriftStep } from "../../state/driftRules";
import type { DriftDecision, DriftDifference, DriftKind } from "../../types";
import { endOf } from "./end";
import { choiceWords, correctionWords, decisionWords, doneWords, notCheckedIn, partsWords, plannedWords, reasonWords, refusalWords, runningWords, titleOf, updateWords, workWords } from "./words";

const old = (id: string, over: Partial<DriftDifference> = {}) => differenceOf(id, "old_text", over);
const built = (over: Partial<DriftDifference["answers"]["built"]>) => {
  const { answers } = old("x");
  return { answers: { ...answers, built: { ...answers.built, ...over } } };
};
const edits = old("x").answers.built.edits;

describe("the words of the steps", () => {
  const [promise, tests] = [{ kind: "missing_work" as const }, { kind: "missing_test" as const }];
  it.each<[string, DriftStep, { kind: DriftKind }[], string]>([
    ["five old texts", "old_text", Array.from({ length: 5 }, () => ({ kind: "old_text" })), "You decided 5 things later than the HLD"],
    ["one old text", "old_text", [{ kind: "old_text" }], "You decided 1 thing later than the HLD"],
    ["promises alone", "missing_work", [promise, promise], "2 promises are not built"],
    ["tests alone", "missing_work", [tests], "1 part has untested behaviors"],
    ["both", "missing_work", [promise, tests, tests], "1 promise is not built, and 2 parts have untested behaviors"],
    ["small corrections", "small", [{ kind: "small" }, { kind: "small" }], "2 small corrections"],
  ])("DRV-FR-SHCD, DRV-FR-GNRR: the title counts %s", (_name, step, open, words) => {
    expect(titleOf(step, open)).toBe(words);
  });

  it.each<[DriftDifference["gap"], boolean, string]>([
    ["closed", true, "The feature is closed. You asked for it."],
    ["no_task", true, "No task holds it. You asked for it."],
    [null, true, "You asked for it."],
    ["closed", false, "The feature is closed."],
  ])("DRV-FR-OJYY: a promise with the gap %s", (gap, isRecommended, words) => {
    const d = differenceOf("m", "missing_work", { gap });
    expect(reasonWords(isRecommended ? d : { ...d, recommended: null })).toBe(words);
  });

  it("DRV-FR-UKJH, DRV-FR-PZRR: the line counts the parts that get tests, and the ones that need none", () => {
    const answered = (kind: DriftKind, answer: DriftDecision) => ({ difference: differenceOf("x", kind), answer });
    expect(choiceWords([answered("missing_work", "design"), answered("missing_test", "design"), answered("missing_test", "built"), answered("missing_test", "later"), answered("missing_work", "later")])).toBe(
      "1 to build, tests for 1 part, no tests for 1 part, 2 for later",
    );
  });

  it("DRV-FR-DROF: the line counts the corrections that become work", () => {
    expect(correctionWords([differenceOf("a", "small"), differenceOf("b", "small", { recommended: { answer: "built", reason: "" } })])).toBe("1 correction for the plan. You can undo it.");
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
    ["missing_work", ["design", "built", "later"], "1 to build, 1 to drop, 1 for later."],
    ["missing_test", ["design"], "Tests for 1 part."],
    ["small", ["design", "design"], "2 small corrections taken."],
    ["small", ["built"], "You answered “Drop it”."],
    ["your_call", ["built"], "You answered “Drop it”."],
    ["your_call", ["keep"], "Both stay."],
    ["your_call", ["later"], "Left for later."],
  ])("DRV-FR-APTU, DRV-FR-UKJH: %s answered with %j", (kind, answers, words) => {
    expect(doneWords(answers.map((answer, i) => ({ difference: differenceOf(`d${i}`, kind), answer })))).toBe(words);
  });

  it.each<[string, "answer" | "other" | undefined, string | null, RegExp]>([
    ["proposal_pending", undefined, "Open the edits", /^Other edits/],
    ["text_changed", "answer", "Ask Gerald for a new text", /^Another answer of yours changed this sentence\.$/],
    ["text_changed", "other", "Ask Gerald for a new text", /^The HLD text changed after the check/],
    ["difference_changed", undefined, null, /^This text changed/],
    ["io", undefined, null, /^The disk is full\.$/],
  ])("DRV-FR-KMMA, DRV-FR-DFCK: the refusal %s by %s offers %s", (code, by, act, text) => {
    const words = refusalWords({ code, by, message: "The disk is full.", answer: "built" }, "Gerald");
    expect(words.act).toBe(act);
    expect(words.text).toMatch(text);
  });
});

describe("the words of the parts", () => {
  const waiting = { state: "waiting" } as const;
  it.each([
    ["it waits", "waiting", [], "The check waits for its turn."],
    ["the parts are not known", "running", [], "The agent divides the work into parts."],
    ["a part works", "running", [partOf("Merges"), partOf("Trust", waiting)], "Comparing Trust now, part 2 of 2"],
    ["the default agent works", "running", [partOf("Merges"), partOf("Trust", waiting)], "Gerald compares Trust now, part 2 of 2", "design"],
    ["the default agent named no next part", "running", [partOf("Merges")], "Gerald compares the documents now.", "design"],
  ] as const)("DRV-FR-CFBP, DRV-FR-VSMC: %s", (_name, state, parts, words, area?: "design") => {
    expect(runningWords(checkOf([], { state, area: area ?? "built" }, [...parts]), "Gerald")).toBe(words);
  });

  it("DRV-FR-WSFY: each part and each thing that was not checked stands with its cause under its part", () => {
    const failed = (cause: string | null) => partOf("Trust", { state: "not_checked", cause });
    expect(
      notCheckedIn([partOf("Merges", { notChecked: [{ what: "the key", why: "It is not in the repository." }] }), failed("execution_timeout"), failed("drift_escalated"), failed("some_new_code"), failed(null), partOf("Refunds", { state: "not_checked", notChecked: [{ what: "The full part", why: "I had no steps left." }] }), partOf("Runs", waiting)]),
    ).toEqual([
      { title: "Merges", things: [{ what: "the key", why: "It is not in the repository." }] },
      { title: "Trust", things: [{ what: "The full part", why: "Because the turn reached its time limit." }] },
      { title: "Trust", things: [{ what: "The full part", why: "Because the agent asked a question in place of an answer." }] },
      { title: "Trust", things: [{ what: "The full part", why: "Because the agent gave no answer that can be used." }] },
      { title: "Trust", things: [{ what: "The full part", why: "Because the agent gave no reason." }] },
      { title: "Refunds", things: [{ what: "The full part", why: "I had no steps left." }] },
    ]);
  });

  it("DRV-FR-TJEM: one line counts the parts that are checked and left", () => {
    const { summary } = checkOf([], {}, [partOf("A"), partOf("B", waiting), partOf("C", waiting)]);
    expect(partsWords(summary, "Gerald")).toBe("1 of 3 parts is checked, and 2 are left.");
    expect(partsWords({ ...summary, parts: { total: 1, checked: 0, left: 1 } }, "Gerald")).toBe("0 of 1 part is checked, and 1 is left.");
    // DRF-FR-QEZN.
    expect(partsWords({ ...summary, end: "turn_end" }, "Gerald")).toBe("Gerald stopped before the end. 1 of 3 parts is checked, and 2 are left.");
  });

  it("DRV-FR-LAHW: the promises of open tasks are counted, and none makes no line", () => {
    expect([0, 1, 4].map((planned) => plannedWords({ planned }))).toEqual(["", "1 more promise is in an open task.", "4 more promises are in open tasks."]);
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
    ["DRV-FR-PUZE: only known differences were found", checkOf([], { knownOpen: 3 }), {}, "Nothing new"],
    ["DRV-FR-PUZE: a known difference is open after the last decision", checkOf([done], { knownOpen: 3 }), {}, "Everything new is decided"],
    ["DCC-FR-NWSK: a check that stopped found nothing yet", checkOf([], { state: "stopped" }), {}, "No difference so far"],
    ["DRV-FR-WSFY: no part was compared", checkOf([], { state: "failed" }, [partOf("A", { state: "not_checked" })]), {}, "The check compared nothing"],
  ])("%s", (_name, check, view, title) => {
    expect(endOf(check, { ...idle, ...view }, "Gerald", true).title).toBe(title);
  });
});
