import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { readFileSync } from "node:fs";

import { settingName } from "../../state/settingNames";
import { EACH_KIND, PLAN, anna, conflictOf, listOf } from "../../test/conflicts";
import {
  answerWords,
  aroundPassage,
  headOf,
  itemOf,
  placeOf,
  questionOf,
  readable,
  takeWords,
  viewOf,
} from "./model";

// A date in words has its year only when it is not the year of today, so today is fixed.
beforeAll(() => void vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 5, 1) }));
afterAll(() => void vi.useRealTimers());

describe("the words of each kind of conflict", () => {
  it.each([
    ["date", "date", "When is Beta due?", "Map, milestone Beta", ["Use 15 March 2027", "Use 28 February 2027"]],
    ["setting", "value", "Which value has “Concurrent implementation runs”?", "Settings → Runs → Implementation", ["Use 2", "Use 6"]],
    ["limit", "value", "Which value has “Total time per run”?", "Settings → Runs → Implementation", ["Use 10 hours", "Use 90 minutes"]],
    ["tree", "tree", "Where does Secure challenge belong?", "Map, task Secure challenge", ["Use Fraud rules", "Use Card capture"]],
    ["folder", "value", "In which folder does Refunds stand?", "Task Refunds", ["Use Pay/In", "Use mine"]],
    ["links", "links", "Which one comes first?", "Map", ["Card form first", "Secure challenge first"]],
    ["presence", "presence", "Does Receipt stay in the plan?", "Map, task Receipt", ["Remove it", "Keep it"]],
    ["passage", "text", "You and Anna changed the same passage", "Task Refunds", ["Use Anna’s", "Use mine"]],
    ["image", "image", "Which picture is right?", "Task Refunds", ["Use Anna’s", "Use mine"]],
    ["edits", "edits", "Refunds is implemented already. What happens with the edits?", "Task Refunds", ["Use Anna’s", "Use mine"]],
    ["agent", "value", "Which title does Helga have?", "Agent Helga", ["Use Designer", "Use Engineer"]],
    ["note", "text", "You and Anna changed the same text", "Note “Ask”", ["Use Anna’s", "Use mine"]],
    ["fileType", "value", "What is rules.md?", "File docs/rules.md", ["Use Specification", "Use Document"]],
    ["hld", "value", "Does “Export” need a ticket?", "HLD part Export", ["Use No ticket", "Use A gap"]],
    ["other", "fallback", "Which version of labels.toml is right?", ".synthesis/labels.toml", ["Use Anna’s", "Use mine"]],
  ])("CFP-FR-FNXT, CFP-FR-STJB, CFP-FR-SQKZ, CFP-FR-YKPU: %s", (kind, view, question, place, buttons) => {
    const conflict = EACH_KIND[kind];
    expect(viewOf(conflict)).toBe(view);
    expect(questionOf(conflict, PLAN)).toBe(question);
    expect(placeOf(conflict, itemOf(conflict, PLAN)).text).toBe(place);
    expect([conflict.inUse, conflict.waiting].map((v) => takeWords(conflict, v, PLAN))).toEqual(buttons);
  });

  it("CFP-FR-ULSH, CFR-FR-LTQC: a kind that this build does not know has the general view", () => {
    const unknown = { ...conflictOf(), piece: { kind: "hologram", key: ["x"] } } as unknown as ReturnType<typeof conflictOf>;
    expect(viewOf(unknown)).toBe("fallback");
    expect(questionOf(unknown)).not.toBe("");
  });

  /** The variants of an enum of the backend, as serde writes them. */
  const variants = (file: string, name: string): string[] => {
    const text = readFileSync(`src-tauri/src/synthesis_store/conflicts/${file}`, "utf8");
    const body = new RegExp(`pub enum ${name} \\{([^}]*)\\}`).exec(text)?.[1] ?? "";
    return [...body.matchAll(/^\s*([A-Z]\w*),/gm)].map(([, word]) => word.replace(/(?!^)[A-Z]/g, "_$&").toLowerCase());
  };

  it("CFP-FR-YKPU, CFR-FR-APGI: each kind of the backend has a case here, a view of its own, and a place", () => {
    const cases = Object.values(EACH_KIND);
    const pieces = variants("pieces.rs", "PieceKind");
    expect(pieces).toContain("presence");
    for (const kind of pieces) {
      const shown = cases.find((c) => c.piece.kind === kind);
      expect(shown, `no case for the piece ${kind}`).toBeDefined();
      // A whole file is the one piece that the general view is for.
      if (shown && kind !== "file") expect(viewOf(shown), kind).not.toBe("fallback");
    }
    const units = variants("tree.rs", "UnitKind");
    expect(units).toContain("file_type");
    for (const kind of units) {
      const shown = cases.find((c) => c.unit.kind === kind);
      expect(shown, `no case for the thing ${kind}`).toBeDefined();
      if (shown) expect(placeOf(shown, itemOf(shown, PLAN)).chip, kind).not.toBe("");
    }
  });

  it("CFP-FR-FNXT, CFP-FR-RXVD: a text takes the question and the answer of the agent", () => {
    const suggestion = { use: "text" as const, text: "Both.", question: "Who is asked?", reason: "r" };
    const conflict = { ...EACH_KIND.note, suggestion };
    expect(questionOf(conflict)).toBe("Who is asked?");
    expect(answerWords(conflict, PLAN)).toBe("both, in one text");
    expect(answerWords({ ...EACH_KIND.presence, suggestion: { use: "waiting", reason: "r" } }, PLAN)).toBe("keep it");
    expect(answerWords({ ...EACH_KIND.setting, suggestion: { reason: "I do not know." } }, PLAN)).toBeNull();
  });

  it("CFP-FR-REKF: the header names one other person, and counts what is left", () => {
    const [a, b] = [conflictOf({ id: "a" }), conflictOf({ id: "b" })];
    const done = { ...a, decision: { use: "in_use" as const, at: "", value: 2 } };
    const ben = conflictOf({ id: "c", inUse: { ...anna(1), by: "Ben" } });
    expect(headOf(listOf([a, b]))).toBe("2 conflicts with Anna");
    expect(headOf(listOf([a, ben]))).toBe("2 conflicts");
    expect(headOf(listOf([done, b]))).toBe("1 of 2 conflicts is left");
    expect(headOf(listOf([done]))).toBe("No conflicts left");
  });

  it("CFP-FR-VFJH: a passage has its section and its neighbors, with no markup characters", () => {
    expect(aroundPassage(EACH_KIND.passage)).toEqual({ above: "Above.", below: "Below.", section: "Rules" });
    expect(readable("## A `b`\n- **c** [d](e)")).toBe("A b\n• c d");
  });
});

describe("the names of the shared settings", () => {
  it.each([
    [["lineEndings"], "Line endings"],
    [["githubPolling", "readyStatus"], "Ready status"],
    [["delivery", "createTypes", "defect"], "Create Types, defect"],
    [["factory", "roles", "floor"], "Role slots, floor"],
  ])("CFP-FR-STJB: %j has the label and the place of its section", (key, label) => {
    const name = settingName(key);
    expect(name.label).toBe(label);
    expect(name.place).toMatch(/^Settings → .+ → .+$/);
  });

  it("CFP-FR-ULSH: a key that this build does not know shows its words", () => {
    expect(settingName(["someNewKey"])).toEqual({ label: "Some new key", place: "Settings" });
  });
});

