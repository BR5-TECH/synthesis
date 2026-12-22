import { describe, expect, it } from "vitest";

import { makeLogRow, makeOutline } from "../../test/graduationFixtures";
import type { GraduationLogSpan, GraduationLogStep } from "../../types";
import {
  BEFORE_FIRST_STEP,
  blockCall,
  blockKeys,
  blockName,
  durationLabel,
  groupRows,
  openingStep,
  plainOutput,
  shortDurationLabel,
  stepTook,
  stepWords,
  stripBlocks,
} from "./runLog";

const T0 = Date.parse("2026-12-21T10:00:00Z");
const at = (seconds: number) => new Date(T0 + seconds * 1000).toISOString();

const step = (title: string | null, over: Partial<GraduationLogStep> = {}): GraduationLogStep => ({
  title,
  status: "done",
  callCount: 0,
  durationMs: 0,
  activeSince: null,
  firstSequence: null,
  ...over,
});

const span = (
  sequence: number,
  from: number,
  to: number | null,
  over: Partial<GraduationLogSpan> = {},
): GraduationLogSpan => ({
  sequence,
  tool: "Bash",
  title: `call ${sequence}`,
  target: null,
  outcome: "finished",
  startedAt: at(from),
  endedAt: to === null ? null : at(to),
  ...over,
});

describe("a span of time", () => {
  it.each([
    [0, "<1s", "<1s"],
    [999, "<1s", "<1s"],
    [59_000, "59s", "59s"],
    [60_000, "1m", "1m"],
    [130_000, "2m 10s", "2m"],
    [3_599_000, "59m 59s", "59m"],
    [3_900_000, "1h 05m", "1h 05m"],
    [-5, "<1s", "<1s"],
  ])("GLW-FR-VSYG, GLW-FR-SIFJ: %d ms reads %s, and %s where there is little room", (ms, long, short) => {
    expect([durationLabel(ms), shortDurationLabel(ms)]).toEqual([long, short]);
  });
});

describe("the groups of the log", () => {
  it("GLW-FR-ENAT: a log with no plan, or with no outline yet, has no group", () => {
    expect(groupRows([makeLogRow(1, "a")], null)).toBeNull();
    expect(groupRows([makeLogRow(1, "a")], makeOutline())).toBeNull();
  });

  it("GLW-FR-YFXO, GLW-FR-ENAT: the groups stand in the order of the plan, with the rows from before it first", () => {
    const outline = makeOutline({
      steps: [step(null, { firstSequence: 1 }), step("Two"), step("One", { firstSequence: 2 })],
    });
    const rows = [
      makeLogRow(1, "a"),
      makeLogRow(2, "b", { step: "One" }),
      // A step that was active again has one group.
      makeLogRow(3, "c", { step: "Two" }),
      makeLogRow(4, "d", { step: "One" }),
    ];
    const groups = groupRows(rows, outline) ?? [];
    expect(groups.map((g) => [g.title, g.rows.map((r) => r.sequence)])).toEqual([
      [BEFORE_FIRST_STEP, [1]],
      ["Two", [3]],
      ["One", [2, 4]],
    ]);
  });

  it("GLW-FR-YFXO: a row of a step that the outline does not hold yet is not lost", () => {
    const groups = groupRows([makeLogRow(9, "new", { step: "Next" })], makeOutline({ steps: [step("One")] }));
    expect(groups?.map((g) => [g.title, g.rows.length])).toEqual([["One", 0], ["Next", 1]]);
  });

  it("GLW-FR-NBJD: the active step that started last is open, else the last one that holds a row", () => {
    const active = (title: string, since: number) =>
      step(title, { status: "in_progress", activeSince: at(since), firstSequence: 1 });
    expect(openingStep(makeOutline({ steps: [active("A", 9), active("B", 3), step("C")] }))).toBe("A");
    // An active step that holds no row yet has nothing to open.
    const empty = step("D", { status: "in_progress", activeSince: at(20) });
    expect(openingStep(makeOutline({ steps: [step("A", { firstSequence: 1 }), empty] }))).toBe("A");
    const ended = [step("A", { firstSequence: 1 }), step("B", { firstSequence: 5 }), step("C")];
    expect(openingStep(makeOutline({ steps: ended }))).toBe("B");
    expect(openingStep(makeOutline({ steps: [step("A")] }))).toBeNull();
    expect(openingStep(null)).toBeNull();
  });

  it("GLW-FR-YFXO, GLW-FR-ENAT: a step says its state in words", () => {
    const words = (status: GraduationLogStep["status"], live: boolean) => stepWords(step("A", { status }), live);
    expect([words("in_progress", true), words("in_progress", false)]).toEqual(["active", "not finished"]);
    expect([words("pending", true), words("pending", false)]).toEqual(["waiting", "not started"]);
    expect([words("done", true), words("skipped", true), words("dropped", true)]).toEqual([
      "done",
      "skipped",
      "dropped",
    ]);
    expect(stepWords(step(null), true)).toBe("");
  });

  it("GLW-FR-YFXO, GLW-FR-SIFJ: a step that is over has a time, and a skipped or an active one has none", () => {
    expect(stepTook(step("A", { durationMs: 5000 }))).toBe(5000);
    expect(stepTook(step("A"))).toBeNull();
    expect(stepTook(step("A", { durationMs: 5000, status: "skipped" }))).toBeNull();
    expect(stepTook(step("A", { durationMs: 5000, activeSince: at(1) }))).toBeNull();
  });
});

describe("the time strip", () => {
  const blocks = (spans: GraduationLogSpan[], seconds = 100, now = seconds) =>
    stripBlocks(makeOutline({ startedAt: at(0), endedAt: at(seconds), live: now !== seconds, spans }), T0 + now * 1000, 1000);
  const places = (spans: GraduationLogSpan[]) =>
    blocks(spans).map((b) => [b.spans.map((s) => s.sequence), b.leftPx, b.widthPx]);

  it("GLW-FR-CKGK: a block stands at its place in time and is as wide as its share", () => {
    expect(places([span(1, 0, 20), span(2, 50, 100)])).toEqual([
      [[1], 0, 200],
      [[2], 500, 500],
    ]);
  });

  it("GLW-FR-CKGK: an instant belongs to the call that started last, so a call in the background keeps the rest", () => {
    expect(places([span(1, 0, 100), span(2, 20, 40)])).toEqual([
      [[1], 0, 200],
      [[2], 200, 200],
      [[1], 400, 600],
    ]);
    // Two parallel calls that started together do not hide each other's end.
    expect(places([span(1, 0, 50), span(2, 0, 20)])).toEqual([
      [[2], 0, 200],
      [[1], 200, 300],
    ]);
  });

  it("GLW-FR-CKGK, GLW-FR-HSFF: short calls share a block of the least width, which takes their worst outcome", () => {
    const [block, ...rest] = blocks([
      span(1, 10, 10),
      span(2, 10, 10, { outcome: "failed" }),
      span(3, 10, 10, { outcome: "stopped" }),
      span(4, 60, 90),
    ]);
    expect(block).toMatchObject({ leftPx: 100, widthPx: 4, outcome: "failed" });
    expect(blockName(block)).toBe("3 calls, 2 with a problem, <1s");
    expect(blockCall(block).sequence).toBe(2);
    expect(rest).toHaveLength(1);
  });

  it("GLW-FR-CKGK: a long call after a short one keeps a block of its own", () => {
    expect(places([span(1, 10, 10), span(2, 10, 60)])).toEqual([
      [[1], 100, 4],
      [[2], 104, 496],
    ]);
  });

  it("GLW-FR-CKGK: a call at the very end stays inside the strip", () => {
    const [block] = blocks([span(1, 100, 100)]);
    expect(block.leftPx + block.widthPx).toBe(1000);
  });

  it("GLW-FR-HSFF: a running call goes on to now, and a call with no result has no time", () => {
    const [running] = blocks([span(1, 50, null, { outcome: "running" })], 60, 100);
    expect(running).toMatchObject({ leftPx: 500, widthPx: 500 });
    expect(blockName(running)).toBe("call 1, running");
    const [lost] = blocks([span(1, 50, null, { outcome: "no_result" })]);
    expect(blockName(lost)).toBe("call 1, no result");
  });

  it("GLW-FR-HSFF: while a turn goes on the strip ends now, also where no call runs", () => {
    const [ended] = blocks([span(1, 0, 50)], 50, 100);
    expect(ended).toMatchObject({ leftPx: 0, widthPx: 500 });
  });

  it("GLW-FR-HSFF, GLW-FR-QMRV: a block keeps its key while the scale grows, so it keeps the focus", () => {
    const spans = [span(1, 0, null, { outcome: "running" }), span(2, 20, 40)];
    const [early, late] = [blocks(spans, 60, 100), blocks(spans, 60, 101)];
    expect(late[1].leftPx).not.toBe(early[1].leftPx);
    expect(blockKeys(late)).toEqual(blockKeys(early));
    expect(blockKeys(early)).toEqual(["1-0", "2-0", "1-1"]);
  });

  it("GLW-FR-CKGK: two thousand calls give no more blocks than the strip has room for", () => {
    const many = Array.from({ length: 2000 }, (_, n) => span(n + 1, n, n));
    const packed = blocks(many, 2000);
    expect(packed.length).toBeLessThanOrEqual(250);
    expect(packed.flatMap((b) => b.spans)).toHaveLength(2000);
    for (const [n, block] of packed.entries()) {
      if (n > 0) expect(block.leftPx).toBeGreaterThanOrEqual(packed[n - 1].leftPx + packed[n - 1].widthPx - 1e-6);
    }
  });

  it("GLW-FR-CKGK: a scope with no readable start, or with no call, has no block", () => {
    expect(stripBlocks(null, T0, 1000)).toEqual([]);
    expect(stripBlocks(makeOutline({ startedAt: "x", spans: [span(1, 0, 1)] }), T0, 1000)).toEqual([]);
    expect(blocks([])).toEqual([]);
  });
});

it("GLW-FR-CVXF: an output is shown without the sequences that only a terminal reads", () => {
  expect(plainOutput("\u001b[1;31mFAIL\u001b[0m a\u001b]8;;x\u0007b [ok]")).toBe("FAIL ab [ok]");
});
