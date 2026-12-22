/**
 * The pass strip (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-OREM
 * through RTL-FR-PEZC, and FRT-FR-KFTA of
 * `../../../specifications/ui/FRT-factory-run-tab.md`).
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { countSteps, passViews, type StepCounts } from "../../state/graduation";
import {
  makeEscalation,
  makeMergeRun,
  makeObservability,
  makePass,
  makeRun,
  type RunOverrides,
} from "../../test/graduationFixtures";
import { item, milestone, revised, steps } from "../../test/timelineFixtures";
import type { GraduationRun, GraduationRunState } from "../../types";
import type { PassRecord } from "../../types/graduationObservability";
import { PassStrip, type PassStripProps } from "./passStrip";

afterEach(cleanup);

const NOW = Date.parse("2026-09-06T09:30:00Z");

function runAt(
  state: GraduationRunState,
  passes: PassRecord[],
  over: RunOverrides = {},
): GraduationRun {
  const { checkpoint, ...rest } = over;
  return makeRun("r1", state, {
    observability: makeObservability({
      currentStage: state === "reviewing" ? "review" : "working",
      passes,
    }),
    checkpoint: { pass: passes[passes.length - 1]?.pass ?? 1, passFloor: 1, passLimit: 4, ...checkpoint },
    ...rest,
  });
}

function strip(run: GraduationRun, over: Partial<PassStripProps> = {}) {
  return render(
    <PassStrip
      run={run}
      views={passViews(run)}
      counts={new Map()}
      recheck={null}
      nowMs={NOW}
      onOpenPass={() => {}}
      {...over}
    />,
  );
}

const box = (name: string) => screen.getByTestId(`run-strip-${name}`);
const bar = (name: string) =>
  [...box(name).querySelectorAll<HTMLElement>(".run-strip__segment")].map(
    (part) => `${part.dataset.state}${part.style.flexGrow ? ` ${part.style.flexGrow}` : ""}`,
  );
const known = (pass: number, counts: StepCounts) => new Map([[pass, counts]]);

const second = makePass({ pass: 2, startedAt: "2026-09-06T09:20:00Z" });

describe("the boxes of the strip", () => {
  it("RTL-FR-OREM, RTL-FR-GVKW, RTL-FR-FZHV, RTL-FR-UEBR: a list of the passes made, the count of those left, and the end", () => {
    strip(runAt("working", [revised(1, ["R1.1", "R1.2"]), second]));
    const list = screen.getByRole("list", { name: "Passes" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(4);
    expect(box("pass-1")).toHaveTextContent("Pass 112 minwork done2 findings");
    expect(box("pass-2")).toHaveTextContent("Pass 210 minwork workingreview next");
    // A pass that the run may never make has no box.
    expect(screen.queryByTestId("run-strip-pass-3")).toBeNull();
    expect(box("left")).toHaveTextContent(/^2 passes left$/);
    expect(box("end")).toHaveTextContent("Doneafter a ready review");
    expect(["pass-1", "pass-2", "end"].map((name) => box(name).dataset.started)).toEqual([
      "true",
      "true",
      "false",
    ]);
    // What has not started has no bar and is no control.
    expect(bar("end")).toEqual([]);
    expect(within(list).getAllByRole("button")).toHaveLength(2);
  });

  it("RTL-FR-GVKW, RTL-FR-OREM: one pass is one word, and the last pass says that it is the last", () => {
    const { unmount } = strip(runAt("working", [revised(1), revised(2), makePass({ pass: 3 })]));
    expect(box("left")).toHaveTextContent(/^1 pass left$/);
    unmount();
    strip(runAt("working", [revised(1), revised(2), revised(3), makePass({ pass: 4 })]));
    expect(box("pass-4")).toHaveTextContent("Pass 4 · last");
    expect(screen.queryByTestId("run-strip-left")).toBeNull();
  });

  it("RTL-FR-GVKW, RTL-FR-FDNN: the count stands after the passes, and before the proof and the end", () => {
    strip(runAt("working", [revised(1), second], { proof: { state: "pending" } as never }));
    const items = within(screen.getByRole("list", { name: "Passes" })).getAllByRole("listitem");
    expect(items.map((entry) => /^(Pass \d|\d passes left|Proof|Done)/.exec(entry.textContent ?? "")?.[0])).toEqual([
      "Pass 1",
      "Pass 2",
      "2 passes left",
      "Proof",
      "Done",
    ]);
  });

  it("RTL-FR-GVKW: a merge run counts the passes that are left the same way", () => {
    const merge = (passes: PassRecord[], checkpoint: RunOverrides["checkpoint"]) =>
      makeMergeRun("m1", "working", {
        observability: makeObservability({ currentStage: "working", passes }),
        checkpoint,
      });
    const { unmount } = strip(merge([makePass()], { pass: 1, passFloor: 1, passLimit: 2 }));
    expect(screen.queryByTestId("run-strip-pass-2")).toBeNull();
    expect(box("left")).toHaveTextContent(/^1 pass left$/);
    unmount();

    // A branch moved after a ready review, so the merge has a new window.
    strip(
      merge([makePass({ status: "passed", verdict: "ready" }), second], { pass: 2, passFloor: 2, passLimit: 3 }),
    );
    expect(screen.queryByTestId("run-strip-pass-1")).toBeNull();
    expect(box("pass-2")).toHaveTextContent("reconciling working");
    expect(box("left")).toHaveTextContent(/^1 pass left$/);
  });

  it("RTL-FR-OREM, RTL-FR-GVKW: before the first dispatch one box for pass 1 says so, with no count", () => {
    strip(
      makeRun("r1", "queued", {
        observability: makeObservability({ passes: [] }),
        checkpoint: { passFloor: 1, passLimit: 4 },
      }),
    );
    expect(screen.queryByTestId("run-strip-left")).toBeNull();
    expect(box("pass-1")).toHaveTextContent("Pass 1not started");
    expect(screen.queryByTestId("run-strip-pass-2")).toBeNull();
  });

  it("RTL-FR-FZHV: a pass that waits in the queue again has not started", () => {
    strip(runAt("queued", [revised(1)], { checkpoint: { pass: 2 } }));
    expect(box("pass-2")).toHaveAttribute("data-started", "false");
    expect(box("pass-2")).toHaveTextContent("Pass 2not started");
    // It has no bar and is no control.
    expect(bar("pass-2")).toEqual([]);
    expect(within(screen.getByRole("list", { name: "Passes" })).getAllByRole("button")).toHaveLength(1);
  });

  it("RTL-FR-FDNN: the proof has a box where its step is on, and the end says how the run ended", () => {
    const { unmount } = strip(runAt("working", [makePass()]));
    expect(screen.queryByTestId("run-strip-proof")).toBeNull();
    unmount();

    const pending = strip(runAt("working", [makePass()], { proof: { state: "pending" } as never }));
    expect(box("proof")).toHaveAttribute("data-started", "false");
    expect(box("proof")).toHaveTextContent("Proofafter the review");
    pending.unmount();

    const ready = makePass({ status: "passed", verdict: "ready" });
    const stopped = strip(
      runAt("interrupted", [ready], {
        proof: { state: "pending" } as never,
        checkpoint: { resumePart: "proof" },
      }),
    );
    expect(box("proof")).toHaveTextContent("Proofstopped");
    stopped.unmount();
    const done = strip(runAt("completed", [ready], { proof: { state: "saved" } as never }));
    expect(box("proof")).toHaveTextContent("Proofsaved");
    expect(box("end")).toHaveTextContent("Donethe run is complete");
    done.unmount();

    // GRU-FR-HNQE: a run that waits for its pull request is not complete.
    const waits = strip(runAt("waiting", [ready]));
    expect(box("end")).toHaveTextContent("Donethe pull request waits");
    waits.unmount();

    strip(runAt("failed", [makePass()]));
    expect(box("end")).toHaveTextContent("Endedthe run failed");
  });

  it("RTL-FR-FDNN, FRT-FR-KFTA: a host puts its Merge box in the place of the end, and it opens the decision", async () => {
    const onOpen = vi.fn();
    const waiting = strip(runAt("working", [makePass()]), { mergeStep: { onOpen: null } });
    expect(screen.queryByTestId("run-strip-end")).toBeNull();
    expect(box("merge")).toHaveTextContent("Mergeno pull request yet");
    expect(box("merge").tagName).toBe("DIV");
    waiting.unmount();

    // A run that failed leaves nothing to merge.
    const failed = strip(runAt("failed", [makePass()]), { mergeStep: { onOpen: null } });
    expect(screen.queryByTestId("run-strip-merge")).toBeNull();
    expect(box("end")).toHaveTextContent("the run failed");
    failed.unmount();

    strip(runAt("completed", [makePass({ verdict: "ready" })]), { mergeStep: { onOpen } });
    await userEvent.click(screen.getByRole("button", { name: /Merge/ }));
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("FRT-FR-KFTA: the Merge box says the state of the pull request in words", () => {
    const words = (["open", "merged", "closed"] as const).map((state) => {
      const run = runAt("completed", [makePass({ verdict: "ready" })]);
      const { unmount } = strip(
        {
          ...run,
          pullRequest: { number: 1, url: "u", state, head: "h", base: "b", createdAt: "x", stateCheckedAt: "x" },
        },
        { mergeStep: { onOpen: null } },
      );
      const held = box("merge").textContent;
      unmount();
      return held;
    });
    expect(words).toEqual([
      "Mergepull request open",
      "Mergepull request merged",
      "Mergepull request closed",
    ]);
  });

  it("RTL-FR-FDNN: a merge run ends with its own merge, also where the host has a Merge box", () => {
    strip(makeMergeRun("m1"), { mergeStep: { onOpen: () => {} } });
    expect(screen.queryByTestId("run-strip-merge")).toBeNull();
    expect(box("end")).toHaveTextContent("Merged");
  });
});

describe("the bar and the line of a pass", () => {
  it("RTL-FR-FWCT: the work part of the current pass is divided by its steps", () => {
    const counts = countSteps(
      steps([
        milestone("A", "done"),
        milestone("B", "in_progress", item("1", "done"), item("2", "in_progress"), item("3", "pending")),
        milestone("C", "pending"),
      ]),
    );
    strip(runAt("working", [makePass()]), { counts: known(1, counts) });
    expect(bar("pass-1")).toEqual(["done 2", "working 1", "waiting 2", "waiting"]);
    expect(box("pass-1")).toHaveTextContent("work 2/5");
  });

  it("RTL-FR-FWCT: between two steps the bar still says that the work goes on, or that it stopped", () => {
    const counts = { done: 2, active: 0, waiting: 1, total: 3 };
    const { unmount } = strip(runAt("working", [makePass()]), { counts: known(1, counts) });
    expect(bar("pass-1")).toEqual(["done 2", "working 1", "waiting 1", "waiting"]);
    unmount();

    strip(runAt("interrupted", [makePass()]), { counts: known(1, counts) });
    expect(bar("pass-1")).toEqual(["done 2", "stopped 1", "waiting 1", "waiting"]);
    // RTL-FR-LNPK, RTL-FR-UEBR: the words say it too.
    expect(box("pass-1")).toHaveTextContent("work 2/3, stopped");
  });

  it("RTL-FR-FWCT, RTL-FR-IXYY: a work turn that ended is complete, and the review part has its verdict", () => {
    const counts = known(1, { done: 1, active: 0, waiting: 2, total: 3 });
    const part = (run: GraduationRun) => {
      const { unmount } = strip(run, { counts });
      const held = bar("pass-1");
      unmount();
      return held;
    };
    const ended = (over: Partial<PassRecord>) => runAt("completed", [makePass(over)]);
    expect(part(runAt("reviewing", [makePass()]))).toEqual(["done", "working"]);
    expect(part(ended({ status: "passed", verdict: "ready" }))).toEqual(["done", "done"]);
    expect(part(ended({ status: "passed", verdict: "revise", advisory: true }))).toEqual(["done", "done"]);
    expect(part(runAt("awaiting_author", [revised(1)]))).toEqual(["done", "revise"]);
    const stopped = runAt("interrupted", [makePass()]);
    stopped.observability!.currentStage = "review";
    expect(part(stopped)).toEqual(["done", "stopped"]);
  });

  it("RTL-FR-LNPK: the review says next, how much it re-checked, its findings, or ready", () => {
    const line = (run: GraduationRun, over: Partial<PassStripProps> = {}) => {
      const { unmount } = strip(run, over);
      const text = box("pass-1").querySelector(".run-strip__line")?.lastElementChild?.textContent;
      unmount();
      return text;
    };
    const reviewing = runAt("reviewing", [makePass()]);
    expect(line(runAt("working", [makePass()]))).toBe("review next");
    expect(line(reviewing, { recheck: { checked: 1, total: 3 } })).toBe("review 1/3 checked");
    expect(line(reviewing, { recheck: { checked: 0, total: 0 } })).toBe("review working");
    expect(line(reviewing)).toBe("review working");
    expect(
      line(
        runAt("awaiting_author", [
          revised(1, ["R1.1"], {
            priorFindings: [
              { id: "R0.1", status: "unresolved" },
              { id: "R0.2", status: "resolved" },
            ],
          }),
        ]),
      ),
    ).toBe("2 findings");
    expect(line(runAt("awaiting_author", [revised(1, ["R1.1"])]))).toBe("1 finding");
    expect(line(runAt("completed", [makePass({ status: "passed", verdict: "ready" })]))).toBe("ready");
  });

  it("RTL-FR-LNPK: the phase that asked the author reads question open", () => {
    const asks = (origin: "work" | "review") =>
      runAt("awaiting_author", [makePass()], { escalation: makeEscalation({ origin }) });
    const { unmount } = strip(asks("work"));
    expect(box("pass-1")).toHaveTextContent("question openreview next");
    unmount();
    strip(asks("review"));
    expect(box("pass-1")).toHaveTextContent("work donequestion open");
  });

  it("RTL-FR-PEZC: a started box is a control that names its pass, its state and its counts", async () => {
    const onOpenPass = vi.fn();
    strip(runAt("working", [revised(1, ["R1.1"]), second]), {
      onOpenPass,
      counts: known(2, { done: 1, active: 1, waiting: 2, total: 4 }),
    });
    const first = screen.getByRole("button", {
      name: "Pass 1, asked for a revision, 12 min, work done, 1 finding",
    });
    const current = screen.getByRole("button", {
      name: "Pass 2, working, 10 min, work 1/4, review next",
    });
    expect(first).not.toHaveAttribute("aria-current");
    expect(current).toHaveAttribute("aria-current", "step");
    expect(current).toHaveAttribute("data-current", "true");
    await userEvent.click(first);
    expect(onOpenPass).toHaveBeenCalledWith(1);
  });
});
