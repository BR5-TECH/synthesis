/**
 * The entries of the run timeline
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-LPTR through
 * RTL-FR-DARU). The states of a pass are covered in
 * `../../state/graduation/timeline.test.ts`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import {
  makeEscalation,
  makeLogs,
  makeMergeRun,
  makeObservability,
  makePass,
  makeRun,
  type RunOverrides,
} from "../../test/graduationFixtures";
import { entry, item, milestone, revised, steps } from "../../test/timelineFixtures";
import { put, resetTimelineBackend, show, stepReads } from "../../test/timelineHarness";
import type { GraduationRunState } from "../../types";
import type { PassRecord, StageTransition } from "../../types/graduationObservability";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

const scrolled = vi.hoisted(() => vi.fn());
// Its rules are covered in `bringIntoView.test.ts`. jsdom has no layout.
vi.mock("./bringIntoView", () => ({
  bringIntoView: (node: Element, headerAlone: boolean) =>
    scrolled(`${node.getAttribute("data-reveal")}${headerAlone ? " alone" : ""}`),
}));

beforeEach(() => {
  resetTimelineBackend();
  scrolled.mockReset();
});
afterEach(() => {
  cleanup();
});

const started: StageTransition[] = [
  { from: "queued", to: "working", pass: 1, at: "2026-09-06T09:00:00Z", reason: "work_started" },
];

function runAt(
  state: GraduationRunState,
  passes: PassRecord[] = [makePass()],
  over: RunOverrides = {},
) {
  const { checkpoint, ...rest } = over;
  return makeRun("r1", state, {
    observability: makeObservability({
      currentStage: state === "reviewing" ? "review" : "working",
      passes,
      stageHistory: started,
    }),
    checkpoint: { pass: passes[passes.length - 1]?.pass ?? 1, passFloor: 1, passLimit: 3, ...checkpoint },
    ...rest,
  });
}

/** Every entry of the timeline: its test id and its header in words. */
function entries(): string[] {
  const list = within(screen.getByTestId("run-timeline")).getAllByRole("list")[0];
  return [...list.children].map((row) => {
    const head = row.querySelector(".run-tl__head");
    return [head?.querySelector(".run-tl__title"), head?.querySelector(".run-tl__words")]
      .map((part) => part?.textContent)
      .filter(Boolean)
      .join(": ");
  });
}

const second = makePass({ pass: 2 });

describe("the order of the timeline", () => {
  it("RTL-FR-LPTR, RTL-FR-SFJU, RTL-FR-UEBR: the queue, each earlier pass, the current one, and what comes next", async () => {
    await show(runAt("working", [revised(1), second]));
    expect(screen.getByRole("region", { name: "Passes and steps" })).toBeInTheDocument();
    expect(entries()).toEqual([
      "Queued: started",
      "Pass 1: asked for a revision",
      "Pass 2 · work: working",
      "Pass 2 · review: waiting",
      "Pass 3, or done: by the verdict",
    ]);
  });

  it("RTL-FR-SFJU: on the last pass the run comes to the author if the review asks again", async () => {
    await show(runAt("working", [revised(1), makePass({ pass: 3 })]));
    expect(entries().slice(-1)[0]).toBe("Done: by the verdict");
    expect(screen.getByTestId("run-timeline-next")).toHaveTextContent(
      "If the review asks again, the run comes to you.",
    );
  });

  it("RTL-FR-LPTR, RTL-FR-GJAC, RTL-FR-SFJU: an end that is reached states its label alone, with its result", async () => {
    await show(runAt("completed", [makePass({ status: "passed", verdict: "ready" })]), {
      end: <p>Made 2 commits.</p>,
    });
    expect(entries()).toEqual([
      "Queued: started",
      "Pass 1 · work: done",
      "Pass 1 · review: ready",
      "Done",
    ]);
    expect(screen.getByTestId("run-timeline-end")).toHaveTextContent("Made 2 commits.");
  });

  it("RTL-FR-LPTR, RTL-FR-GJAC: a ready run whose result was not written is blocked at its end", async () => {
    await show(runAt("blocked", [makePass({ status: "passed", verdict: "ready" })]));
    expect(entries().slice(-1)[0]).toBe("Done: blocked");
  });

  it("RTL-FR-LPTR, RTL-FR-AALI: a run that failed or was discarded says so at its end", async () => {
    await show(runAt("failed"));
    expect(entries().slice(-1)[0]).toBe("Ended: failed");
    cleanup();
    await show(runAt("discarded"));
    expect(entries().slice(-1)[0]).toBe("Ended: discarded");
  });

  it("RTL-FR-LPTR: a run that ended in the queue stopped there, and made no pass", async () => {
    await show(
      makeRun("r1", "discarded", {
        observability: makeObservability({ currentStage: "done", passes: [], stageHistory: [] }),
      }),
    );
    expect(entries()).toEqual(["Queued: stopped", "Ended: discarded"]);
  });

  it("RTL-FR-GZJJ: a merge run has its own words, and no text calls a step a milestone", async () => {
    put("m1", "working", 1, steps([milestone("Join both sides", "in_progress")]));
    const { container } = await show(makeMergeRun("m1", "working", { checkpoint: { passLimit: 2 } }));
    expect(entries()).toEqual([
      "Queued: started",
      "Pass 1 · reconciling: working",
      "Pass 1 · reviewing: waiting",
      "Pass 2, or merged: by the verdict",
    ]);
    // RTL-FR-RLOW
    expect(container.textContent).not.toMatch(/milestone/i);
  });

  it("RTL-FR-RLOW: the visible words of a run with steps, items and a revision say step", async () => {
    put("r1", "working", 1, steps([milestone("Settle", "in_progress", item("Lock", "in_progress"))]));
    const { container } = await show(runAt("working"));
    await screen.findByText("Settle");
    expect(container.textContent).not.toMatch(/milestone/i);
    expect(screen.getByRole("list", { name: "Steps of pass 1" })).toBeInTheDocument();
  });

  it("RTL-FR-YXWK: a stopped phase names the short cause", async () => {
    await show(
      runAt("interrupted", undefined, {
        interruption: { reason: "author_pause", at: "2026-09-06T09:08:00Z", detail: "" },
      }),
    );
    expect(screen.getByTestId("run-timeline-work")).toHaveTextContent("stoppedyou paused it");
    expect(screen.getByTestId("run-timeline-review")).not.toHaveTextContent("you paused it");
  });

  it("RTL-FR-GJAC, RTL-FR-YXWK: the proof has an entry once it starts, and a stop in it shows there", async () => {
    const ready = [makePass({ status: "passed", verdict: "ready" })];
    await show(runAt("proving", ready, { proof: { state: "running" } as never }), {
      proof: <p>Making the proof</p>,
    });
    expect(entries().slice(-1)[0]).toBe("Proof of delivery: working");
    expect(screen.getByTestId("run-timeline-proof")).toHaveTextContent("Making the proof");
    cleanup();
    await show(
      runAt("interrupted", ready, {
        proof: { state: "pending" } as never,
        checkpoint: { resumePart: "proof" },
        interruption: { reason: "execution_timeout", at: "2026-09-06T09:08:00Z", detail: "" },
      }),
    );
    expect(screen.getByTestId("run-timeline-proof")).toHaveTextContent(
      "stoppedthe turn reached its time limit",
    );
  });
});

describe("a spent pass budget", () => {
  it("RTL-FR-GJAC: the entry counts the findings that stand", async () => {
    await show(
      runAt("awaiting_author", [revised(1, ["R1.1"])], {
        checkpoint: { passLimit: 1, findings: [entry("R1.1"), entry("R1.2"), entry("R1.3", "resolved")] },
      }),
    );
    expect(screen.getByTestId("run-timeline-spent")).toHaveTextContent(
      "Pass budget spentwaiting for you2 findings stand. Continue gives the run its passes again.",
    );
    expect(screen.queryByTestId("run-timeline-next")).toBeNull();
  });

  it("RTL-FR-GJAC: a run with no findings ledger counts those of its last review", async () => {
    await show(runAt("awaiting_author", [revised(1, ["R1.1"])]));
    expect(screen.getByTestId("run-timeline-spent")).toHaveTextContent("1 finding stands.");
  });

  it("RTL-FR-GJAC: a question is not a spent budget", async () => {
    await show(runAt("awaiting_author", [makePass()], { escalation: makeEscalation() }));
    expect(screen.queryByTestId("run-timeline-spent")).toBeNull();
    expect(screen.getByTestId("run-timeline-work")).toHaveTextContent("waiting for you");
  });
});

describe("an earlier pass", () => {
  const run = () =>
    runAt("working", [revised(1, ["R1.1", "R1.2"], { rationale: "Two things." }), second], {
      checkpoint: { findings: [entry("R1.1"), entry("R1.2", "resolved")] },
    });
  const toggle = () =>
    within(screen.getByTestId("run-timeline-pass-1")).getByRole("button", { name: /^Pass 1/ });

  it("RTL-FR-CSZH: it is folded to its verdict, one sentence, its finding IDs and its time", async () => {
    await show(run());
    const pass = screen.getByTestId("run-timeline-pass-1");
    expect(pass).toHaveTextContent("2 major. 1 still open.");
    expect(pass).toHaveTextContent("12 min");
    const tags = [...pass.querySelectorAll(".run-tl__tag")];
    expect(tags.map((tag) => [tag.textContent, tag.getAttribute("data-resolved")])).toEqual([
      ["R1.1", null],
      ["R1.2 resolved", "true"],
    ]);
    expect(tags[1].querySelector("svg")).not.toBeNull();
    // Its steps are not read before the author opens it.
    expect(stepReads().map((read) => read.pass.pass)).toEqual([2]);
  });

  it("RTL-FR-NVFD, RTL-FR-WLNG: opened, it shows its steps and its review as they ended, and is read once", async () => {
    put("r1", "working", 1, steps([milestone("Read the code", "done"), milestone("Check", "in_progress")]));
    await show(run());
    const control = toggle();
    expect(control).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(control);
    expect(control).toHaveAttribute("aria-expanded", "true");
    const pass = screen.getByTestId("run-timeline-pass-1");
    const list = await within(pass).findByRole("list", { name: "Steps of pass 1" });
    expect(list).toHaveTextContent("not finished: Check");
    expect(within(pass).getAllByTestId("graduation-finding")).toHaveLength(2);
    expect(scrolled).toHaveBeenLastCalledWith("entry-1");

    scrolled.mockClear();
    await userEvent.click(control);
    expect(list).not.toBeVisible();
    // A long pass that closes can leave its header above the visible part.
    expect(scrolled).toHaveBeenCalledWith("entry-1 alone");
    await userEvent.click(control);
    expect(list).toBeVisible();
    expect(stepReads().filter((read) => read.pass.pass === 1)).toHaveLength(1);
  });

  it("RTL-FR-NVFD: the first drawing and a new pass scroll nothing, and an open pass stays open", async () => {
    const { change } = await show(run());
    expect(scrolled).not.toHaveBeenCalled();
    await userEvent.click(toggle());
    scrolled.mockClear();
    await change(runAt("working", [revised(1, ["R1.1"]), revised(2, ["R2.1"]), makePass({ pass: 3 })]));
    expect(screen.getByTestId("run-timeline-pass-2")).toBeInTheDocument();
    expect(toggle()).toHaveAttribute("aria-expanded", "true");
    expect(scrolled).not.toHaveBeenCalled();
  });

  it("RTL-FR-HGAS, RTL-FR-MHOG: an open earlier pass has its own Log controls and names the review profile", async () => {
    const onActivateStage = vi.fn();
    const logs = makeLogs({ activity: [{ phaseId: "review", pass: 1 }] });
    await show({ ...run(), logs }, { onActivateStage, reviewProfile: "Claude Code" });
    await userEvent.click(toggle());
    await userEvent.click(screen.getByRole("button", { name: "Log of pass 1 review" }));
    expect(onActivateStage).toHaveBeenCalledWith("review", 1);
    expect(screen.getAllByTestId("run-timeline-review-profile")).toHaveLength(2);
  });

  it("RTL-FR-NVFD: a pass whose agent reported no steps says so, and the current pass has no fold", async () => {
    await show(run());
    await userEvent.click(toggle());
    expect(await screen.findByText("The agent reported no steps in this pass.")).toBeInTheDocument();
    for (const id of ["run-timeline-work", "run-timeline-review"]) {
      expect(screen.getByTestId(id).querySelector(".run-tl__toggle")).toBeNull();
    }
  });
});

describe("the parts of a pass", () => {
  it("RTL-FR-HGAS, GRU-FR-TQJW, GRU-FR-VKPD: Log opens the phase whose log holds something, and another says why not", async () => {
    const onActivateStage = vi.fn();
    await show(
      runAt("working", undefined, {
        logs: makeLogs({ activity: [{ phaseId: "working", pass: 1 }] }),
      }),
      { onActivateStage },
    );
    await userEvent.click(screen.getByRole("button", { name: "Log of pass 1 work" }));
    expect(onActivateStage).toHaveBeenCalledWith("working", 1);
    const review = screen.getByRole("button", { name: /^Log of pass 1 review\. .*no log yet/i });
    expect(review).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(review);
    expect(onActivateStage).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("run-timeline-log-queued")).toBeInTheDocument();
  });

  it("RTL-FR-MVQK: what the pass was asked to do and what the next turn was told are whole, and closed at first", async () => {
    const task = "Line one.\n\nLine <b>two</b>.";
    await show(
      runAt("awaiting_author", [
        revised(1, ["R1.1"], { task, nextInstruction: "Settle R1.1." }),
      ]),
    );
    const asked = screen.getByText("What this pass was asked to do").closest("details")!;
    const told = screen.getByText("What the next turn was told").closest("details")!;
    expect(asked.open).toBe(false);
    expect(told.open).toBe(false);
    expect(asked.querySelector("p")?.textContent).toBe(task);
    expect(told.querySelector("p")?.textContent).toBe("Settle R1.1.");
  });

  it("RTL-FR-MVQK: a text that the author opened does not stay open on the next pass", async () => {
    const { change } = await show(runAt("working"));
    const details = () => screen.getByText("What this pass was asked to do").closest("details")!;
    details().open = true;
    await change(runAt("working", [revised(1), second]));
    expect(details().open).toBe(false);
  });

  it("RTL-FR-PDYN: the work names the findings that the review before it left open", async () => {
    await show(
      runAt("working", [revised(1, ["R1.1", "R1.2"]), second], {
        checkpoint: { findings: [entry("R1.1"), entry("R1.2", "resolved"), entry("R1.3")] },
      }),
    );
    expect(screen.getByTestId("run-timeline-carried")).toHaveTextContent(
      "In from the review:R1.1 majorR1.3 major",
    );
    cleanup();
    await show(runAt("working"));
    expect(screen.queryByTestId("run-timeline-carried")).toBeNull();
  });

  it("RTL-FR-BUPD: a pass lists its own branch updates, and names the paths that conflicted", async () => {
    const update = {
      requestedAt: "2026-09-06T09:10:00Z",
      completedAt: "2026-09-06T09:10:05Z",
      sourceBranch: "main",
      failure: null,
      updatedPaths: 1,
    };
    await show(
      runAt("working", [revised(1), second], {
        branchUpdates: [
          { ...update, pass: 1, result: "up_to_date", conflictingPaths: [] },
          { ...update, pass: 2, result: "updated", conflictingPaths: ["src/a.rs"] },
        ],
      }),
    );
    const listed = screen.getByRole("list", { name: "Branch updates of pass 2" });
    expect(within(listed).getAllByRole("listitem")).toHaveLength(1);
    expect(listed).toHaveTextContent("Update from main: merged, with conflicts.src/a.rs");
    expect(screen.queryByRole("list", { name: "Branch updates of pass 1" })).toBeNull();
    const earlier = within(screen.getByTestId("run-timeline-pass-1"));
    await userEvent.click(earlier.getByRole("button", { expanded: false }));
    expect(screen.getByRole("list", { name: "Branch updates of pass 1" })).toHaveTextContent(
      "Update from main: nothing new.",
    );
  });

  it("RTL-FR-DARU: what the host says of the work stands at the current pass alone", async () => {
    await show(runAt("working", [revised(1), second]), { workDetail: <p>2 of 4 tasks</p> });
    expect(screen.getByTestId("run-timeline-work")).toHaveTextContent("2 of 4 tasks");
    expect(screen.getAllByText("2 of 4 tasks")).toHaveLength(1);
  });
});
