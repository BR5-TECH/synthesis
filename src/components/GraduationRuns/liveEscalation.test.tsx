/**
 * GRU-FR-TWVA / GRU-FR-APOD / GRU-FR-XKCB / GEA-FR-EZLF: a run that asks the
 * author while its turn still runs. The region renders the escalation and the
 * answering surface, keeps the controls of the run's state, and counts down
 * the minutes the agent waits. The clock is fake, so no result depends on how
 * fast the test runs.
 */

import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

import { resetLogBufferForTest } from "../../logging";
import { forgetEveryDraft } from "../../state/escalationDrafts";
import { makeEscalation, makeObservability, makeQueue, makeRun } from "../../test/graduationFixtures";
import type { GraduationRun, GraduationRunState } from "../../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
  emit: () => Promise.resolve(),
}));

import { RunRegion } from "./region";

const NOW = "2026-09-06T09:20:00Z";
const IN_25_MIN = "2026-09-06T09:45:00Z";

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);

beforeEach(() => {
  act$.mockClear();
  onAnswered.mockClear();
  pressedRef.current = null;
  vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
  vi.setSystemTime(new Date(NOW));
  resetLogBufferForTest();
  forgetEveryDraft();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "append_log_records") return undefined;
    if (cmd === "answer_graduation_escalation") return undefined;
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

/** A run whose agent asked through the escalation tool, live where `liveUntil` is given. */
function asking(state: GraduationRunState = "working", liveUntil: string | null = IN_25_MIN): GraduationRun {
  return makeRun("r1", state, {
    observability: makeObservability({
      currentStage: state === "reviewing" ? "review" : "working",
      stageCondition: "waiting",
    }),
    escalation: makeEscalation({
      route: "tool",
      raisedAt: "2026-09-06T09:16:00Z",
      ...(liveUntil ? { liveUntil } : {}),
    }),
  });
}

const act$ = vi.fn(async () => true);
const pressedRef = { current: null };
const onAnswered = vi.fn();

function region(run: GraduationRun, aside?: ReactNode) {
  return render(
    <RunRegion
      run={run}
      runs={[run]}
      queue={makeQueue([run])}
      capacity={null}
      busy={false}
      act={act$}
      onActivateStage={() => {}}
      onAnswered={onAnswered}
      onRestarted={() => {}}
      refusal={null}
      pressedRef={pressedRef}
      openRestart={false}
      onRestartOpened={() => {}}
      escalationAside={aside}
    />,
  );
}

// GRU-FR-APOD: the state sentence of the run, under the pass strip.
const progress = () => screen.getByTestId("graduation-condition");
const liveNote = () => screen.queryByTestId("graduation-escalation-live");

describe("a turn that waits for the author's answer", () => {
  it("GRU-FR-TWVA, GRU-FR-XKCB: a working run with an open tool-form escalation offers the answering surface", () => {
    region(asking("working"), <p data-testid="host-aside">aside</p>);
    expect(screen.getByTestId("graduation-escalation")).toBeInTheDocument();
    expect(screen.getByText("Which unit should paging move by?")).toBeInTheDocument();
    // The host's aside follows the answering surface, as it does for a rest.
    expect(screen.getByTestId("host-aside")).toBeInTheDocument();
  });

  it("GRU-FR-TWVA: the run keeps every control of its state", () => {
    region(asking("working"));
    const foot = document.querySelector(".graduation__foot") as HTMLElement;
    expect(foot.querySelector("[data-action='pause']")).not.toBeNull();
    expect(foot.querySelector("[data-action='discard']")).not.toBeNull();
    // A working run offers no Continue.
    expect(foot.querySelector("[data-action='continue']")).toBeNull();
  });

  it("GRU-FR-TWVA: a reviewing run with an open tool-form escalation offers it too", () => {
    region(asking("reviewing"));
    expect(screen.getByTestId("graduation-escalation")).toBeInTheDocument();
    expect(progress()).toHaveTextContent("The agent waits for your answer · 25 min left");
  });

  it("GRU-FR-XKCB: an envelope escalation that a working run still names offers no answer", () => {
    region(makeRun("r1", "working", { escalation: makeEscalation() }));
    expect(screen.queryByTestId("graduation-escalation")).toBeNull();
  });

  it("GRU-FR-APOD: the state sentence says that the agent waits and counts down each minute", () => {
    region(asking("working"));
    expect(progress()).toHaveTextContent("The agent waits for your answer · 25 min left");
    act(() => {
      vi.advanceTimersByTime(60_000);
    });
    expect(progress()).toHaveTextContent("The agent waits for your answer · 24 min left");
    act(() => {
      vi.advanceTimersByTime(23 * 60_000);
    });
    expect(progress()).toHaveTextContent("The agent waits for your answer · 1 min left");
  });

  it("GRU-FR-APOD: after live_until, the state sentence says that the agent stops to wait", () => {
    region(asking("working"));
    act(() => {
      vi.advanceTimersByTime(25 * 60_000);
    });
    expect(progress()).toHaveTextContent("The agent stops to wait for your answer");
    expect(progress()).not.toHaveTextContent("min left");
    // GXD-FR-SDJY: the escalation stays open, so the surface stays.
    expect(screen.getByTestId("graduation-escalation")).toBeInTheDocument();
  });

  it("GRU-FR-APOD, GXD-FR-SDJY: a wait the backend ended says that the agent stops to wait", () => {
    region(asking("working", null));
    expect(progress()).toHaveTextContent("The agent stops to wait for your answer");
    expect(screen.getByTestId("graduation-escalation")).toBeInTheDocument();
    expect(liveNote()).toBeNull();
  });

  it("GEA-FR-EZLF: the head says that the agent waits and the minutes left, each minute", () => {
    region(asking("working"));
    const head = screen.getByTestId("discussion-questions").querySelector("header") as HTMLElement;
    expect(head).toHaveTextContent("Work turn");
    expect(liveNote()).toHaveTextContent("The agent waits for your answer · 25 min left");
    expect(head).toContainElement(liveNote());
    act(() => {
      vi.advanceTimersByTime(60_000);
    });
    expect(liveNote()).toHaveTextContent("24 min left");
    act(() => {
      vi.advanceTimersByTime(24 * 60_000);
    });
    expect(liveNote()).toBeNull();
  });

  it("GEA-FR-EZLF: a rest in awaiting_author says nothing of a wait", () => {
    region(makeRun("r1", "awaiting_author", { escalation: makeEscalation() }));
    expect(screen.getByTestId("graduation-escalation")).toBeInTheDocument();
    expect(liveNote()).toBeNull();
  });

  it("GEA-FR-EZLF, GEA-FR-VWQH: a live escalation submits as one at rest", async () => {
    region(asking("working"));
    fireEvent.click(screen.getByRole("radio", { name: "By record" }));
    fireEvent.click(screen.getByTestId("discussion-questions-submit"));
    await act(async () => {});
    expect(calls("answer_graduation_escalation")).toEqual([
      [
        "answer_graduation_escalation",
        { runId: "r1", answers: [{ position: 1, answer: "record", summary: "By record" }] },
      ],
    ]);
    expect(onAnswered).toHaveBeenCalledTimes(1);
  });
});
