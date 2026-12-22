/**
 * The run timeline inside the run region: what the region puts in it, and what
 * it keeps apart between two runs
 * (`../../../specifications/ui/RTL-run-timeline.md`,
 * `../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-BRJS).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import {
  makeEscalation,
  makeLogs,
  makeMergeRun,
  makeObservability,
  makePass,
  makeRun,
} from "../../test/graduationFixtures";
import { backend, invoked, openAll, resetRunsBackend } from "../../test/graduationRunsHarness";
import { entry, item, milestone, revised, steps } from "../../test/timelineFixtures";
import { append, pageOf, put, resetTimelineBackend, type LogRead } from "../../test/timelineHarness";
import { makeQueue } from "../../test/graduationFixtures";
import type { GraduationRun } from "../../types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

beforeEach(() => {
  resetTimelineBackend();
  resetRunsBackend();
  const base = invoked.getMockImplementation()!;
  invoked.mockImplementation(async (command: string, args) =>
    command === "read_graduation_logs"
      ? pageOf(args as unknown as LogRead)
      : base(command, args),
  );
});
afterEach(cleanup);

async function serve(...runs: GraduationRun[]) {
  backend.queue = makeQueue(runs);
  await openAll();
  return screen.findByRole("region", { name: "The selected run" });
}

const ready = makePass({ status: "passed", verdict: "ready", endedAt: "2026-09-06T09:09:00Z" });

describe("two runs", () => {
  const run = (id: string) =>
    makeRun(id, "working", {
      checkpoint: { pass: 2, passFloor: 1, passLimit: 3 },
      observability: makeObservability({ passes: [revised(1), makePass({ pass: 2 })] }),
    });
  const select = (id: string) => userEvent.click(screen.getByRole("button", { name: `Run ${id}` }));
  const first = () =>
    within(screen.getByTestId("run-timeline-pass-1")).getByRole("button", { name: /^Pass 1/ });

  it("RTL-FR-DMRK: no open pass, no step and no earlier step goes from one run to the next", async () => {
    for (const id of ["a", "b"]) {
      put(id, "working", 1, steps([milestone(`Past of ${id}`, "done")]));
      put(id, "working", 2, steps([milestone(`Now of ${id}`, "in_progress")]));
    }
    await serve(run("a"), run("b"));
    await select("a");
    await userEvent.click(first());
    expect(await screen.findByText("Past of a")).toBeInTheDocument();
    for (const id of ["b", "a", "b"]) {
      await select(id);
      await append(id);
      expect(await screen.findByText(`Now of ${id}`)).toBeInTheDocument();
      expect(first()).toHaveAttribute("aria-expanded", "false");
      expect(screen.queryByText(/^Past of/)).toBeNull();
      expect(screen.getAllByTestId("run-timeline-milestone")).toHaveLength(1);
    }
    // The steps of an earlier pass are those of the run now selected.
    await userEvent.click(first());
    expect(await screen.findByText("Past of b")).toBeInTheDocument();
    expect(screen.queryByText("Past of a")).toBeNull();
  });
});

describe("what the region puts in the timeline", () => {
  it("RTL-FR-GIHW, GRU-FR-NQLG: the side column holds the findings, the path lists and the Escalations log, in order", async () => {
    const region = await serve(
      makeRun("r1", "working", {
        checkpoint: {
          changedPaths: ["src/a.ts"],
          hiddenPaths: ["dist/"],
          findings: [entry("R1.1")],
          decisions: [
            { question: "Which unit?", answer: "Record", origin: "work", pass: 1 } as never,
          ],
        },
      }),
    );
    const side = region.querySelector(".run-timeline__side")!;
    const order = [
      "run-findings-ledger",
      "graduation-changes",
      "graduation-hidden",
      "graduation-escalations-log",
    ].map((id) => within(side as HTMLElement).getByTestId(id));
    for (let at = 1; at < order.length; at += 1) {
      expect(
        order[at - 1].compareDocumentPosition(order[at]) & Node.DOCUMENT_POSITION_FOLLOWING,
      ).toBeTruthy();
    }
  });

  it("GRU-FR-LKDU, GRU-FR-HFOJ: the Agent notes stand below the escalation and above the Escalations log, and the Follow-ups below the notes", async () => {
    const region = await serve(
      makeRun("r1", "working", {
        checkpoint: {
          changedPaths: ["src/a.ts"],
          decisions: [
            { question: "Which unit?", answer: "Record", origin: "work", pass: 1 } as never,
          ],
        },
        agentNotes: [
          { id: "n1", level: "warning", text: "A risk.", turnKind: "work", pass: 1, at: "2026-09-06T09:05:00Z", state: "new" },
        ],
        followUps: [
          {
            id: "f1",
            kind: "defect",
            title: "A defect",
            description: "d",
            reason: "r",
            turnKind: "work",
            pass: 1,
            at: "2026-09-06T09:05:00Z",
            state: "proposed",
          },
        ],
      } as never),
    );
    const side = region.querySelector(".run-timeline__side") as HTMLElement;
    const order = [
      "graduation-changes",
      "graduation-agent-notes",
      "graduation-follow-ups",
      "graduation-escalations-log",
    ].map((id) => within(side).getByTestId(id));
    for (let at = 1; at < order.length; at += 1) {
      expect(
        order[at - 1].compareDocumentPosition(order[at]) & Node.DOCUMENT_POSITION_FOLLOWING,
      ).toBeTruthy();
    }
    expect(screen.getAllByTestId("graduation-agent-notes")).toHaveLength(1);
  });

  it("GRU-FR-LKDU, GRU-FR-HFOJ: a run with no note and no follow-up shows neither list", async () => {
    await serve(makeRun("r1", "working"));
    expect(screen.queryByTestId("graduation-agent-notes")).toBeNull();
    expect(screen.queryByTestId("graduation-follow-ups")).toBeNull();
  });

  it("RTL-FR-GJAC, GRU-FR-DRXO: the proof line stands in the entry of the proof", async () => {
    await serve(
      makeRun("r1", "proving", {
        observability: makeObservability({ passes: [ready] }),
        proof: { state: "running" } as never,
      }),
    );
    expect(await screen.findByTestId("run-timeline-proof")).toContainElement(
      screen.getByTestId("graduation-proof"),
    );
    expect(screen.getAllByTestId("graduation-proof")).toHaveLength(1);
  });

  it("RTL-FR-GJAC, GRU-FR-JRMA: the end of a merge run holds its result, and its conflicts are reviewed", async () => {
    await serve(
      makeMergeRun("m1", "completed", {
        observability: makeObservability({
          currentStage: "done",
          stageCondition: "complete",
          passes: [ready],
        }),
        merge: { result: { published: "commit", commit: "9f2c1ab4d5", mergedPaths: ["a.ts"] } },
      }),
    );
    const end = await screen.findByTestId("run-timeline-end");
    expect(end).toContainElement(screen.getByTestId("graduation-merge-result"));
    // RTL-FR-XUCR
    expect(screen.getByTestId("run-conflict-C1")).toHaveTextContent("reviewed");
  });

  it("RTL-FR-GJAC: the end of a draft run holds its commits", async () => {
    await serve(
      makeRun("r1", "completed", {
        commits: ["a".repeat(40), "b".repeat(40)],
        observability: makeObservability({ currentStage: "done", passes: [ready] }),
      }),
    );
    expect(await screen.findByTestId("run-timeline-end")).toContainElement(
      screen.getByTestId("graduation-commits"),
    );
  });

  it("RTL-FR-HGAS, GLW-FR-ALZI: the Log of the end opens the log window at the end", async () => {
    await serve(
      makeRun("r1", "completed", {
        logs: makeLogs({ activity: [{ phaseId: "done", pass: null }] }),
        observability: makeObservability({ currentStage: "done", passes: [ready] }),
      }),
    );
    await userEvent.click(await screen.findByTestId("run-timeline-log-done"));
    expect(await screen.findByTestId("graduation-log-window")).toHaveAttribute("data-phase", "done");
  });
});

describe("the log of an earlier pass", () => {
  it("RTL-FR-HGAS, GLW-FR-ELJO: the Log of pass 1 opens the window on pass 1", async () => {
    await serve(
      makeRun("r1", "working", {
        checkpoint: { pass: 2, passFloor: 1, passLimit: 3 },
        logs: makeLogs({
          activity: [
            { phaseId: "working", pass: 1 },
            { phaseId: "working", pass: 2 },
          ],
        }),
        observability: makeObservability({
          passes: [revised(1), makePass({ pass: 2 })],
          stageHistory: [1, 2].map((pass) => ({
            from: "queued",
            to: "working",
            pass,
            at: "2026-09-06T09:00:00Z",
            reason: "work_started",
          })),
        }),
      }),
    );
    await userEvent.click(
      within(await screen.findByTestId("run-timeline-pass-1")).getByRole("button", { name: /^Pass 1/ }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Log of pass 1 work" }));
    const list = within(await screen.findByTestId("glw-pass-list"));
    expect(list.getByRole("button", { current: true })).toHaveTextContent("Pass 1");
  });
});

describe("the question of a run", () => {
  const settle = steps([milestone("Settle", "in_progress", item("Gate", "in_progress"))]);
  const step = async () => (await screen.findByText("Gate")).closest("li")!;
  const answer = async () => {
    await userEvent.click(await screen.findByRole("radio", { name: "By segment" }));
    await userEvent.click(screen.getByTestId("discussion-questions-submit"));
  };

  it("RTL-FR-HJEI, RTL-FR-THRT: it is answered at its step, and the answer is then in the Escalations log", async () => {
    put("r1", "working", 1, settle);
    await serve(makeRun("r1", "awaiting_author", { escalation: makeEscalation() }));
    const at = await step();
    expect(at).toContainElement(screen.getByTestId("graduation-escalation"));
    expect(screen.getAllByTestId("graduation-escalation")).toHaveLength(1);

    backend.queue = makeQueue([
      makeRun("r1", "working", {
        checkpoint: {
          decisions: [
            { question: "Which unit?", answer: "By segment", origin: "work", pass: 1 } as never,
          ],
        },
      }),
    ]);
    await answer();
    await waitFor(() => expect(screen.queryByTestId("run-timeline-question")).toBeNull());
    expect(screen.queryByTestId("run-open-question")).toBeNull();
    expect(screen.getByTestId("graduation-escalations-log")).toHaveTextContent("1 decision");
  });

  it("RTL-FR-HJEI, GEA-FR-TEMG: a refused answer stays at the step with its alert", async () => {
    backend.refusals.answer_graduation_escalation = "run_state_not_permitted";
    put("r1", "working", 1, settle);
    await serve(makeRun("r1", "awaiting_author", { escalation: makeEscalation() }));
    const at = await step();
    await answer();
    expect(await within(at).findByRole("alert")).toBeInTheDocument();
    expect(within(at).getByRole("radio", { name: "By segment" })).toBeChecked();
    expect(screen.getByTestId("run-open-question")).toBeInTheDocument();
  });

  it("RTL-FR-HJEI, GEA-FR-WQZH: the question of a merge run stands at its step, with its paths and its publication", async () => {
    put("m1", "working", 1, settle);
    await serve(makeMergeRun("m1", "awaiting_author", { escalation: makeEscalation() }));
    const at = await step();
    expect(within(at).getByTestId("graduation-merge-context")).toHaveTextContent("GRD-graduation.md");
    expect(screen.getAllByTestId("graduation-escalation")).toHaveLength(1);
  });

  it("RTL-FR-JGVW, GRU-FR-FZCN: a run at a version this build does not recognise still asks its question, once", async () => {
    await serve(
      makeRun("r1", "awaiting_author", {
        escalation: makeEscalation(),
        observability: makeObservability({ observabilityVersion: 2 as 1 }),
      }),
    );
    expect(await screen.findAllByTestId("graduation-escalation")).toHaveLength(1);
    expect(screen.queryByTestId("run-timeline")).toBeNull();
    expect(screen.queryByTestId("run-open-question")).toBeNull();
  });
});

describe("the condition line", () => {
  const condition = () => screen.queryByTestId("graduation-condition");

  it.each([
    ["its total time limit", { reason: "total_time_limit", limitMs: 1, usedMs: 1 }],
    ["red checks", { reason: "checks_not_passed", cause: "checks_red", checks: [] }],
    ["its plan", { reason: "plan_findings", threadId: "t", findings: [] }],
  ])("GRU-FR-BRJS: a run at rest on %s has a paragraph of its own, so the line says nothing", async (_label, rest) => {
    await serve(
      makeRun("r1", "awaiting_author", { rest: { at: "2026-09-06T09:09:00Z", ...rest } as never }),
    );
    expect(await screen.findByTestId("run-timeline")).toBeInTheDocument();
    expect(condition()).toBeNull();
  });

  it.each([
    ["completed", "Made 0 commits on the work stream."],
    ["discarded", "Discarded. Nothing it committed was undone."],
  ] as const)("GRU-FR-BRJS: a %s run states its outcome", async (state, outcome) => {
    await serve(makeRun("r1", state));
    expect(await screen.findByTestId("graduation-condition")).toHaveTextContent(outcome);
  });

  it("GRU-FR-BRJS: a run that works says so, with its pass", async () => {
    await serve(
      makeRun("r1", "working", { checkpoint: { pass: 2, passFloor: 1, passLimit: 4 } }),
    );
    expect(await screen.findByTestId("graduation-condition")).toHaveTextContent(
      "Working · pass 2 of 4",
    );
  });
});

describe("a step of a run that stopped", () => {
  it("RTL-FR-MQEN, RTL-FR-JMEL: it reads not finished, and nothing shows as working", async () => {
    put("r1", "working", 1, steps([milestone("Settle", "in_progress", item("Lock", "in_progress"))]));
    const region = await serve(
      makeRun("r1", "interrupted", {
        interruption: { reason: "author_pause", at: "2026-09-06T09:08:00Z", detail: "" },
      }),
    );
    const row = (await screen.findByText("Lock")).closest("li")!;
    expect(row).toHaveTextContent("not finished");
    expect(region.querySelector(".run-timeline .dot--live")).toBeNull();
  });
});
