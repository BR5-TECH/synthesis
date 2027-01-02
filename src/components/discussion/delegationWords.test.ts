/** The words and the marks of delegated work (`DLC-delegation-card.md`). */
import { describe, expect, it } from "vitest";

import type { DelegationTaskState, RemoteTask } from "../../types";
import { STATE_MARKS, stateText, summaryOf, workTime } from "./delegationWords";

const START = "2026-02-01T00:00:00Z";
const remote = {} as RemoteTask;
/** A task that started on this computer, unless `over` says something else. */
const one = (state: DelegationTaskState, over: { startedAt?: null; remote?: RemoteTask } = {}) => ({
  state,
  startedAt: START,
  ...over,
});

describe("summaryOf", () => {
  it.each([
    ["counts each state while a task works", [one("failed"), one("done"), one("working"), one("queued")], "4 agents, 1 works, 1 is queued, 1 is done, 1 failed"],
    ["puts what needs the author first", [one("working", { remote }), one("working", { remote }), one("input_required", { remote }), one("awaiting_approval", { remote })], "4 remote agents, 1 needs you, 2 work, 1 needs input"],
    ["says remote only when all tasks are remote", [one("working", { remote }), one("working")], "2 agents, 2 work"],
    ["says only what went wrong when all ended", [one("done"), one("failed"), one("cancelled"), one("interrupted")], "4 agents worked on this, 1 failed, 1 was cancelled, 1 was interrupted"],
    ["says that agents worked when one of them started", [one("done"), one("refused", { startedAt: null })], "2 agents worked on this, 1 was not sent"],
    ["has no count when all is done", [one("done")], "1 agent worked on this"],
    ["does not say that an agent worked when none started", [one("cancelled", { startedAt: null }), one("cancelled", { startedAt: null })], "2 agents, 2 were cancelled"],
  ])("DLC-FR-AGNI, DLC-FR-KZRM: %s", (_name, tasks, text) => {
    const { lead, counts } = summaryOf(tasks);
    expect([lead, ...counts.map((count) => count.text)].join(", ")).toBe(text);
  });
});

describe("stateText", () => {
  const now = Date.parse("2026-02-01T00:01:05Z");
  it.each<[DelegationTaskState, string, string | null, string | null, string]>([
    ["queued", "waits", null, null, "Queued"],
    ["working", "agent", START, null, "Working 1:05"],
    ["done", "merged", START, "2026-02-01T01:00:09Z", "Done in 1:00:09"],
    ["failed", "failed", START, "2026-02-01T00:00:50Z", "Failed after 0:50"],
    ["cancelled", "none", null, "2026-02-01T00:00:50Z", "Cancelled"],
    ["interrupted", "none", START, null, "Interrupted"],
    ["awaiting_approval", "you", null, null, "Waiting for approval"],
    ["input_required", "waits", START, null, "Needs input"],
    ["refused", "none", null, null, "Not sent"],
  ])("DLC-FR-PBHT, DLC-FR-NILP, DLC-FR-SJXE: %s", (state, mark, startedAt, endedAt, text) => {
    expect(stateText({ state, startedAt, endedAt }, now)).toBe(text);
    expect(STATE_MARKS[state]).toBe(mark);
  });
});

describe("workTime", () => {
  // Local times, as the author reads them.
  const now = Date.parse("2026-02-01T12:00:00");
  it.each<[string, string, readonly (string | null)[], string]>([
    ["counts to now while a task has not ended", "2026-02-01T11:58:00", ["2026-02-01T11:59:00", null], "2:00"],
    ["ends with the last task", "2026-02-01T10:12:00", ["2026-02-01T10:13:00", "2026-02-01T10:17:00", "2026-02-01T10:15:00"], "10:12 – 10:17"],
    ["is one time where the two are equal", "2026-02-01T10:12:00", ["2026-02-01T10:12:20"], "10:12"],
    ["names the days where they are different", "2026-01-31T23:58:00", ["2026-02-01T00:03:00"], "Yesterday 23:58 – Today 00:03"],
  ])("DLC-FR-OVHD: %s", (_name, createdAt, ends, text) => {
    const tasks = ends.map((endedAt) => ({ state: endedAt ? ("done" as const) : ("working" as const), endedAt }));
    expect(workTime({ createdAt, tasks }, now)).toBe(text);
  });
});
