// @vitest-environment jsdom
/**
 * The passes of a run, as the strip and the timeline show them
 * (`../../../specifications/ui/RTL-run-timeline.md`).
 */
import { describe, expect, it } from "vitest";

import {
  makeEscalation,
  makeMergeRun,
  makeObservability,
  makePass,
  makeRun,
  type RunOverrides,
} from "../../test/graduationFixtures";
import { entry, item, milestone, revised, steps } from "../../test/timelineFixtures";
import type { GraduationRunState } from "../../types";
import type { PassRecord, StageTransition } from "../../types/graduationObservability";
import {
  carriedInto,
  conflictSteps,
  endEntryState,
  endLabel,
  entryStateLabel,
  hasBegun,
  passSentence,
  passesLeft,
  passViews,
  phaseWords,
  proofEntryState,
  restsOnSpentBudget,
  reviewFindingCount,
  speakingSteps,
  stripPasses,
} from "./timeline";

type Stage = "queued" | "working" | "review" | "done";

const move = (from: Stage, to: Stage, pass = 1, at = "2026-09-06T09:05:00Z"): StageTransition => ({
  from,
  to,
  pass,
  at,
  reason: "work_started",
});

/** A run whose record stands at `stage`, on the pass of its last record. */
function at(
  state: GraduationRunState,
  stage: Stage,
  passes: PassRecord[] = [makePass()],
  over: RunOverrides = {},
  stageHistory: StageTransition[] = [move("queued", "working")],
) {
  const { checkpoint, ...rest } = over;
  return makeRun("r1", state, {
    observability: makeObservability({ currentStage: stage, passes, stageHistory }),
    checkpoint: { pass: passes[passes.length - 1]?.pass ?? 1, passFloor: 1, passLimit: 4, ...checkpoint },
    ...rest,
  });
}

const last = (run: ReturnType<typeof makeRun>) => {
  const views = passViews(run);
  return views[views.length - 1];
};
const statesOf = (run: ReturnType<typeof makeRun>) => {
  const view = last(run);
  return [view.work, view.review];
};

const paused = { reason: "author_pause" as const, at: "2026-09-06T09:08:00Z", detail: "" };

describe("the words of a run", () => {
  const openspec = (phase: "propose" | "apply" | "rework") =>
    makeRun("r1", "working", {
      openspec: { change: "add-x", phase } as never,
    });

  it("RTL-FR-GZJJ: each kind of run names its two phases", () => {
    expect(phaseWords(makeRun("r1"))).toEqual({ work: "work", review: "review" });
    expect(phaseWords(openspec("propose"))).toEqual({ work: "work", review: "review" });
    expect(phaseWords(openspec("apply"))).toEqual({ work: "tasks", review: "verify" });
    expect(phaseWords(openspec("rework"))).toEqual({ work: "reworking", review: "reviewing" });
    expect(phaseWords(makeMergeRun("m1"))).toEqual({ work: "reconciling", review: "reviewing" });
  });

  it("RTL-FR-AALI: the end has the label of the kind of run, and of how it ended", () => {
    const pull = (source: "upstream" | "default_branch") => ({
      merge: {
        pull: {
          branch: "main",
          upstream: "origin/main",
          source,
          worktreePath: "/w",
          strategy: "merge" as const,
        },
      },
    });
    const ended = {
      observability: makeObservability({ currentStage: "done", stageCondition: "stopped" }),
    };
    expect(endLabel(makeRun("r1"))).toBe("Done");
    expect(endLabel(makeRun("r1", "completed"))).toBe("Done");
    expect(endLabel(makeRun("r1", "failed"))).toBe("Ended");
    expect(endLabel(makeRun("r1", "discarded"))).toBe("Ended");
    expect(endLabel(openspec("apply"))).toBe("Landed");
    expect(endLabel({ ...openspec("apply"), ...ended, state: "failed" })).toBe("Not landed");
    expect(endLabel({ ...openspec("rework"), ...ended, state: "discarded" })).toBe("Not proposed");
    expect(endLabel(makeMergeRun("m1"))).toBe("Merged");
    expect(endLabel(makeMergeRun("m1", "failed", ended))).toBe("Not merged");
    expect(endLabel(makeMergeRun("m1", "completed", pull("upstream")))).toBe("Pulled");
    expect(endLabel(makeMergeRun("m1", "discarded", { ...ended, ...pull("upstream") }))).toBe("Not pulled");
    expect(endLabel(makeMergeRun("m1", "working", pull("default_branch")))).toBe("Updated");
    expect(endLabel(makeMergeRun("m1", "failed", { ...ended, ...pull("default_branch") }))).toBe("Not updated");
  });

  it("RTL-FR-LPTR: each state has its words", () => {
    expect(
      (["waiting", "working", "done", "revise", "question", "stopped", "blocked", "failed"] as const).map(
        entryStateLabel,
      ),
    ).toEqual([
      "waiting",
      "working",
      "done",
      "asked for a revision",
      "waiting for you",
      "stopped",
      "blocked",
      "failed",
    ]);
  });
});

describe("the two phases of the pass a run is on", () => {
  it("RTL-FR-JMEL, RTL-FR-LPTR: the phase that works, and the phase beside it", () => {
    expect(statesOf(at("working", "working"))).toEqual(["working", "waiting"]);
    expect(statesOf(at("reviewing", "review"))).toEqual(["done", "working"]);
  });

  it.each([
    ["interrupted", "stopped"],
    ["blocked", "blocked"],
  ] as const)("RTL-FR-JMEL: a run that is %s shows the phase it stands in as %s", (state, words) => {
    expect(statesOf(at(state, "working"))).toEqual([words, "waiting"]);
    expect(statesOf(at(state, "review"))).toEqual(["done", words]);
  });

  it.each([
    ["failed", "failed"],
    ["discarded", "stopped"],
  ] as const)("RTL-FR-JMEL: a run that is %s shows the phase it left last", (state, words) => {
    const left = (from: Stage) =>
      at(state, "done", undefined, {}, [move("queued", "working"), move(from, "done")]);
    expect(statesOf(left("working"))).toEqual([words, "waiting"]);
    expect(statesOf(left("review"))).toEqual(["done", words]);
  });

  it("RTL-FR-JMEL: a run that was sent round again waits in the phase it resumes at", () => {
    const run = (resumePart: "work" | "review") =>
      at("queued", "queued", undefined, { checkpoint: { resumePart } });
    expect(statesOf(run("work"))).toEqual(["waiting", "waiting"]);
    expect(statesOf(run("review"))).toEqual(["done", "waiting"]);
  });

  it("RTL-FR-LPTR: a question stands in the phase whose turn asked it", () => {
    const asked = (origin: "work" | "review", stage: Stage) =>
      at("awaiting_author", stage, undefined, { escalation: makeEscalation({ origin }) });
    expect(statesOf(asked("work", "working"))).toEqual(["question", "waiting"]);
    // The turn that asked wins over the stage of the record.
    expect(statesOf(asked("review", "working"))).toEqual(["done", "question"]);
  });

  it("RTL-FR-HJEI, RTL-FR-LPTR: a turn that asked and still runs waits for the author too", () => {
    const asks = (state: "working" | "reviewing", route: "tool" | "envelope") =>
      at(state, state === "working" ? "working" : "review", undefined, {
        escalation: makeEscalation({ origin: state === "working" ? "work" : "review", route }),
      });
    expect(statesOf(asks("working", "tool"))).toEqual(["question", "waiting"]);
    expect(statesOf(asks("reviewing", "tool"))).toEqual(["done", "question"]);
    // A record that still names a question that is answered asks nothing.
    expect(statesOf(asks("working", "envelope"))).toEqual(["working", "waiting"]);
  });

  it("RTL-FR-LPTR: a verdict gives the state of its review", () => {
    const with_ = (over: Partial<PassRecord>, state: GraduationRunState = "completed") =>
      last(at(state, "done", [makePass({ status: "passed", ...over })]));
    expect(with_({ verdict: "ready" })).toMatchObject({ review: "done", verdict: "ready" });
    expect(with_({ verdict: "revise", advisory: true })).toMatchObject({
      review: "done",
      verdict: "advisory",
    });
    expect(with_({ verdict: "revise", status: "failed" }, "awaiting_author")).toMatchObject({
      work: "done",
      review: "revise",
      verdict: "revise",
    });
  });

  it("RTL-FR-YXWK: a stop names its short cause at the phase that stopped", () => {
    const cause = (state: GraduationRunState, over: RunOverrides) =>
      last(at(state, "working", undefined, over)).cause;
    expect(cause("interrupted", { interruption: paused })).toBe("you paused it");
    expect(cause("interrupted", { interruption: { ...paused, reason: "execution_timeout" } })).toBe(
      "the turn reached its time limit",
    );
    expect(cause("awaiting_author", { rest: { reason: "total_time_limit" } as never })).toBe(
      "the run reached its total time limit",
    );
    expect(cause("awaiting_author", { rest: { reason: "checks_not_passed" } as never })).toBe(
      "the required checks did not pass",
    );
    expect(cause("awaiting_author", { rest: { reason: "plan_findings" } as never })).toBe(
      "the plan needs your decision",
    );
    // The region states a question and a blocker itself.
    expect(cause("awaiting_author", { escalation: makeEscalation() })).toBeNull();
    expect(cause("blocked", { blocker: { code: "x", message: "m" } as never })).toBeNull();
    expect(cause("working", {})).toBeNull();
  });
});

describe("a review that sent its pass back to its own work", () => {
  // OPU-FR-FDCW: the record keeps `working` and holds the verdict.
  const open = revised(1, ["R1.1"], { status: "working", endedAt: null });
  const history = [move("queued", "working"), move("review", "working", 1, "2026-09-06T09:30:00Z")];
  const run = (state: GraduationRunState, over: RunOverrides = {}) =>
    at(state, "working", [open], { ...over, checkpoint: { findings: [entry("R1.1")] } }, history);
  const held = steps([milestone("M", "done", item("Fix", "done", "R1.1"))]);

  it("RTL-FR-JMEL: the work of the pass goes on, and its verdict does not speak for it", () => {
    expect(last(run("working"))).toMatchObject({ work: "working", review: "waiting", verdict: null });
  });

  it("RTL-FR-JMEL, RTL-FR-YXWK: a stop in that turn shows as a stop with its cause", () => {
    expect(last(run("interrupted", { interruption: paused }))).toMatchObject({
      work: "stopped",
      review: "waiting",
      cause: "you paused it",
    });
  });

  it("RTL-FR-FZZP: steps older than that verdict say nothing of its findings", () => {
    const read = (time: string) => ({ steps: held, atMs: Date.parse(time) });
    const speaking = (time: string) =>
      speakingSteps(run("working"), last(run("working")), read(time)).steps;
    expect(speaking("2026-09-06T09:20:00Z")).toBeNull();
    expect(speaking("2026-09-06T09:31:00Z")).toBe(held);
  });
});

describe("the steps that speak", () => {
  const read = { steps: steps([milestone("M", "done")]), atMs: Date.parse("2026-09-06T09:20:00Z") };

  it("RTL-FR-FZZP: the steps of a pass speak until its review gives a verdict", () => {
    const works = at("working", "working", [revised(1), makePass({ pass: 2 })], {}, [
      move("review", "working", 2, "2026-09-06T09:12:00Z"),
    ]);
    expect(speakingSteps(works, last(works), read)).toEqual({ steps: read.steps, live: true });
    const rests = at("awaiting_author", "review", [revised(1)]);
    expect(speakingSteps(rests, last(rests), read)).toEqual({ steps: null, live: false });
    expect(speakingSteps(rests, null, read).steps).toBeNull();
    expect(speakingSteps(works, last(works), null).steps).toBeNull();
  });

  it("RTL-FR-XUCR: a verdict changes nothing of what the steps say of a conflict", () => {
    const rests = at("awaiting_author", "review", [revised(1)]);
    expect(conflictSteps(rests, read.steps)).toEqual({ steps: read.steps, live: false });
  });
});

describe("the passes in order", () => {
  it("RTL-FR-LPTR: two records of one pass show the later one", () => {
    const views = passViews(at("working", "working", [revised(1), makePass({ pass: 1, task: "Again" })]));
    expect(views).toHaveLength(1);
    expect(views[0].record?.task).toBe("Again");
  });

  it("RTL-FR-LPTR: a run that never left the queue has no pass", () => {
    const discarded = at("discarded", "done", [], {}, [move("queued", "done")]);
    expect(passViews(discarded)).toEqual([]);
    expect(passViews(at("queued", "queued", [], {}, []))).toEqual([]);
  });

  it("RTL-FR-JGVW: a record of an unknown version has no pass", () => {
    expect(
      passViews(
        makeRun("r1", "working", {
          observability: makeObservability({ observabilityVersion: 2 as 1 }),
        }),
      ),
    ).toEqual([]);
  });

  const strip = (run: ReturnType<typeof makeRun>) =>
    stripPasses(run, passViews(run)).map(
      (held) => `${held.pass}${held.view ? "*" : ""}${held.last ? " last" : ""}`,
    );

  const left = (run: ReturnType<typeof makeRun>) => passesLeft(run, passViews(run));

  it("RTL-FR-OREM, RTL-FR-GVKW: the strip ends with the pass the run is on, and counts the ones that are left", () => {
    const run = at("working", "working", [revised(1), makePass({ pass: 2 })]);
    expect(strip(run)).toEqual(["1*", "2*"]);
    expect(left(run)).toBe(2);
    const last = at("reviewing", "review", [1, 2, 3].map((pass) => revised(pass)).concat(makePass({ pass: 4 })));
    expect(strip(last)).toEqual(["1*", "2*", "3*", "4* last"]);
    expect(left(last)).toBe(0);
    // A Continue gave the run a new window.
    const again = [1, 2, 3].map((pass) => revised(pass));
    const continued = at("working", "working", [...again, makePass({ pass: 4 })], {
      checkpoint: { passFloor: 4, passLimit: 6 },
    });
    expect(strip(continued)).toEqual(["4*"]);
    expect(left(continued)).toBe(2);
    const window = (passes: number, passLimit: number) =>
      at("working", "working", [...again, revised(4), revised(5), makePass({ pass: 6 })].slice(0, passes), {
        checkpoint: { passFloor: 4, passLimit },
      });
    expect(strip(window(6, 6))).toEqual(["4*", "5*", "6* last"]);
    expect(left(window(6, 6))).toBe(0);
    // A window of one pass has no last one.
    expect(strip(window(4, 4))).toEqual(["4*"]);
    expect(left(window(4, 4))).toBe(0);
  });

  it("RTL-FR-OREM, RTL-FR-GVKW: a run that waits in the queue again counts from the pass it waits for", () => {
    const again = at("queued", "queued", [revised(1)], { checkpoint: { pass: 2 } });
    expect(strip(again)).toEqual(["1*", "2*"]);
    expect(left(again)).toBe(2);
    const continued = at("queued", "queued", [1, 2, 3, 4].map((pass) => revised(pass)), {
      checkpoint: { pass: 5, passFloor: 5, passLimit: 8 },
    });
    expect(strip(continued)).toEqual(["5*"]);
    expect(left(continued)).toBe(3);
  });

  it("RTL-FR-GVKW: no pass is left after an end or a ready review, and one that rests can make another", () => {
    const passes = [makePass({ status: "passed", verdict: "ready" })];
    for (const state of ["completed", "failed", "discarded"] as const) {
      expect(left(at(state, "done", passes))).toBe(0);
      expect(left(at(state, "done"))).toBe(0);
    }
    expect(left(at("reviewing", "review", passes))).toBe(0);
    expect(left(at("reviewing", "review", [revised(1, [], { advisory: true })]))).toBe(0);
    expect(left(at("awaiting_author", "review", [revised(1)]))).toBe(3);
    expect(left(at("interrupted", "working"))).toBe(3);
  });

  it("RTL-FR-OREM: a window of one pass names no last pass, and the pass of the run always shows", () => {
    const one = { checkpoint: { passFloor: 1, passLimit: 1 } };
    expect(strip(at("working", "working", [makePass()], one))).toEqual(["1*"]);
    expect(strip(at("working", "working", [revised(1), makePass({ pass: 2 })], one))).toEqual([
      "1*",
      "2*",
    ]);
  });

  it("RTL-FR-OREM, RTL-FR-GVKW: before the first dispatch the strip has one pass and counts none", () => {
    const queued = makeRun("r1", "queued", {
      observability: makeObservability({ passes: [] }),
      checkpoint: { passFloor: 1, passLimit: 4 },
    });
    expect(strip(queued)).toEqual(["1"]);
    expect(left(queued)).toBe(0);
  });

  it("RTL-FR-FZHV: a pass that waits in the queue with no record has not begun", () => {
    const again = at("queued", "queued", [revised(1)], { checkpoint: { pass: 2 } });
    expect(passViews(again).map(hasBegun)).toEqual([true, false]);
  });
});

describe("what a pass started with, and what its review gave", () => {
  const findings = [
    entry("R1.1", "open", { unresolvedCount: 1 }),
    entry("R1.2", "resolved"),
    entry("R2.1"),
  ];
  const second = revised(2, ["R2.1"], {
    priorFindings: [
      { id: "R1.1", status: "unresolved", note: "Still wrong." },
      { id: "R1.2", status: "resolved" },
    ],
  });
  const run = at("working", "working", [revised(1, ["R1.1", "R1.2"]), second, makePass({ pass: 3 })], {
    checkpoint: { findings },
  });
  const views = passViews(run);
  const carried = (at_: number) => carriedInto(run, views[at_]).map((held) => held.id);

  it("RTL-FR-PDYN: a pass started with what its review re-checked, and the current one with what is open", () => {
    expect(carried(0)).toEqual([]);
    expect(carried(1)).toEqual(["R1.1", "R1.2"]);
    expect(carried(2)).toEqual(["R1.1", "R2.1"]);
  });

  it("RTL-FR-CSZH: the sentence counts the new findings and those still open", () => {
    expect(views.map(passSentence)).toEqual(["2 major. 1 still open.", "1 major. 1 still open.", ""]);
  });

  it("RTL-FR-LNPK: a review counts its new and its unresolved findings together", () => {
    expect(views.slice(0, 2).map(reviewFindingCount)).toEqual([2, 2]);
  });
});

describe("the proof and the end", () => {
  const proof = (state: string, run: GraduationRunState, over: RunOverrides = {}) =>
    proofEntryState(makeRun("r1", run, { proof: { state } as never, ...over }));

  it("RTL-FR-FDNN, RTL-FR-GJAC: the proof step has a state only where it is not off", () => {
    expect(proof("off", "completed")).toBeNull();
    expect(proofEntryState(makeRun("r1"))).toBeNull();
    expect(proof("pending", "working")).toBe("waiting");
    expect(proof("running", "proving")).toBe("working");
    expect(proof("running", "completed")).toBe("working");
    expect(proof("saved", "completed")).toBe("done");
    expect(proof("missing", "completed")).toBe("failed");
  });

  it("RTL-FR-YXWK, RTL-FR-JMEL: a run that stopped in its proof shows the stop there", () => {
    const over = { interruption: paused, checkpoint: { resumePart: "proof" as const } };
    expect(proof("pending", "interrupted", over)).toBe("stopped");
    expect(proof("pending", "interrupted", { interruption: paused })).toBe("waiting");
  });

  it("RTL-FR-GJAC: the end is reached, or waits, or is blocked by its result", () => {
    const end = (state: GraduationRunState, passes = [makePass()]) => {
      const run = at(state, "review", passes);
      return endEntryState(run, passViews(run));
    };
    const ready = [makePass({ status: "passed", verdict: "ready" })];
    expect(end("completed", ready)).toBe("done");
    expect(end("failed")).toBe("failed");
    expect(end("discarded")).toBe("stopped");
    expect(end("working")).toBe("waiting");
    expect(end("blocked", ready)).toBe("blocked");
    expect(end("blocked")).toBe("waiting");
  });

  it("RTL-FR-GJAC: only a rest on a revise, with no other reason, is a spent budget", () => {
    const spent = (over: RunOverrides, state: GraduationRunState = "awaiting_author") => {
      const run = at(state, "review", [revised(1)], over);
      return restsOnSpentBudget(run, passViews(run));
    };
    expect(spent({})).toBe(true);
    expect(spent({ escalation: makeEscalation() })).toBe(false);
    expect(spent({ rest: { reason: "total_time_limit" } as never })).toBe(false);
    expect(spent({ blocker: { code: "x", message: "m" } as never })).toBe(false);
    expect(spent({}, "interrupted")).toBe(false);
  });
});
