/**
 * What the run timeline reads, when it reads again, and what it brings into view
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-GIHW, RTL-FR-LILR,
 * RTL-FR-OWMG through RTL-FR-STKO).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Profiler } from "react";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { flushLogs } from "../../logging";
import {
  makeEscalation,
  makeLogPage,
  makeMergeRun,
  makeObservability,
  makePass,
  makeRun,
  type RunOverrides,
} from "../../test/graduationFixtures";
import { entry, item, milestone, revised, steps } from "../../test/timelineFixtures";
import {
  answerWith,
  append,
  invoked,
  listened,
  pageOf,
  put,
  resetTimelineBackend,
  show,
  stepReads,
  timelineOf,
} from "../../test/timelineHarness";
import type { GraduationLogPage, GraduationRunState } from "../../types";
import type { PassRecord } from "../../types/graduationObservability";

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
  vi.useRealTimers();
});

function runAt(
  id: string,
  state: GraduationRunState,
  passes: PassRecord[] = [makePass()],
  over: RunOverrides = {},
) {
  const { checkpoint, ...rest } = over;
  return makeRun(id, state, {
    observability: makeObservability({
      currentStage: state === "reviewing" ? "review" : "working",
      passes,
    }),
    checkpoint: { pass: passes[passes.length - 1].pass, passFloor: 1, passLimit: 3, ...checkpoint },
    ...rest,
  });
}

const second = makePass({ pass: 2 });
const one = (title: string, over = {}) => steps([milestone(title, "in_progress")], over);

/** A read that the test answers when it wants to. */
function deferred() {
  let settle: (page: GraduationLogPage | Error) => void = () => {};
  const page = new Promise<GraduationLogPage>((resolve, reject) => {
    settle = (value) => (value instanceof Error ? reject(value) : resolve(value));
  });
  return { page, settle: (value: GraduationLogPage | Error) => act(async () => settle(value)) };
}

describe("the layout", () => {
  it("RTL-FR-GIHW: the strip stands over the timeline, and the side column has its parts in order", async () => {
    const { container } = await show(
      makeMergeRun("m1", "working", { checkpoint: { findings: [entry("R1.1")] } }),
      { between: <p>Steering</p>, side: <p>Paths</p> },
    );
    const root = container.firstElementChild!;
    expect([...root.children].map((part) => part.className || part.textContent)).toEqual([
      "run-strip",
      "Steering",
      "run-timeline__columns",
    ]);
    const side = container.querySelector(".run-timeline__side")!;
    expect(
      [...side.children].map((part) => part.getAttribute("data-testid") ?? part.textContent),
    ).toEqual(["run-conflicts-ledger", "run-findings-ledger", "Paths"]);
  });
});

describe("the reads of the current pass", () => {
  it("RTL-FR-OWMG, RTL-FR-NTFC: the newest snapshot of the work turn, by kind and one record", async () => {
    put("r1", "working", 1, one("Old"));
    put("r1", "working", 1, one("New"));
    await show(runAt("r1", "working"));
    expect(screen.getByText("New")).toBeInTheDocument();
    expect(screen.queryByText("Old")).toBeNull();
    expect(stepReads()).toEqual([
      expect.objectContaining({
        runId: "r1",
        phaseId: "working",
        pass: { kind: "pass", pass: 1 },
        stream: "activity",
        limit: 1,
        kinds: ["milestone"],
      }),
    ]);
  });

  it("RTL-FR-OWMG: an append of the run's activity reads again, and another append does not", async () => {
    put("r1", "working", 1, one("Old"));
    await show(runAt("r1", "working"));
    const before = stepReads().length;
    await append("another-run");
    await append("r1", "structured");
    expect(stepReads()).toHaveLength(before);
    put("r1", "working", 1, one("New"));
    await append("r1");
    expect(screen.getByText("New")).toBeInTheDocument();
    expect(stepReads()).toHaveLength(before + 1);
  });

  it("RTL-FR-OWMG: appends that arrive during a read ask for one more read", async () => {
    await show(runAt("r1", "working"));
    const held = deferred();
    let asked = 0;
    answerWith((read) => {
      if (read.kinds.length !== 1) return undefined;
      asked += 1;
      return asked === 1 ? held.page : undefined;
    });
    await append("r1");
    await append("r1");
    await append("r1");
    expect(asked).toBe(1);
    await held.settle(makeLogPage());
    expect(asked).toBe(2);
  });

  it("RTL-FR-OWMG: while the review works, its appends read the review turn and leave the work steps", async () => {
    put("r1", "working", 1, steps([milestone("Work step", "done")]));
    await show(runAt("r1", "reviewing"));
    expect(screen.getByText("Work step")).toBeInTheDocument();
    const phases = () => stepReads().map((read) => read.phaseId);
    expect(phases().sort()).toEqual(["review", "working"]);
    put("r1", "review", 1, one("Review step"));
    await append("r1");
    expect(screen.getByText("Review step")).toBeInTheDocument();
    expect(phases().filter((phase) => phase === "working")).toHaveLength(1);
  });

  it("RTL-FR-OWMG: a new pass whose snapshot has the same number and the same text still shows its steps", async () => {
    for (const pass of [1, 2]) put("r1", "working", pass, one("Same step"));
    const { change } = await show(runAt("r1", "working"));
    await change(runAt("r1", "working", [revised(1), second]));
    expect(screen.getByRole("list", { name: "Steps of pass 2" })).toHaveTextContent("Same step");
  });

  it("RTL-FR-OWMG, RTL-FR-QAMA, RTL-FR-MQEN: a run that stops ends its steps, its listener and its time", async () => {
    const off = vi.fn();
    listened.mockImplementation(async () => off);
    put("r1", "working", 1, one("Held"));
    const { change } = await show(runAt("r1", "working"));
    const subscribed = listened.mock.calls.length;
    await change(runAt("r1", "interrupted"));
    expect(screen.getByText("Held").closest("li")).toHaveTextContent("not finished");
    expect(screen.getByTestId("run-timeline-work")).not.toHaveTextContent("updated");
    expect(off).toHaveBeenCalledTimes(subscribed);
    expect(listened.mock.calls.length).toBe(subscribed);
    const reads = stepReads().length;
    await append("r1");
    expect(stepReads()).toHaveLength(reads);
  });

  it("RTL-FR-OWMG: a new pass starts with no step of the pass before", async () => {
    put("r1", "working", 1, one("First pass step"));
    const { change } = await show(runAt("r1", "working"));
    await change(runAt("r1", "working", [revised(1), second]));
    expect(screen.queryByText("First pass step")).toBeNull();
    expect(stepReads().slice(-1)[0]?.pass.pass).toBe(2);
  });
});

describe("a read that gives nothing new", () => {
  it.each([
    ["fails", () => Promise.reject(new Error("read failed"))],
    ["answers unavailable", async () => makeLogPage({ status: "unavailable" })],
    [
      "holds no snapshot",
      async (read: Parameters<typeof pageOf>[0]) => {
        put(read.runId, "working", 1, "no snapshot");
        return pageOf(read);
      },
    ],
  ])("RTL-FR-COWN: a read that %s leaves the steps as they were", async (_label, reply) => {
    put("r1", "working", 1, one("Held"));
    await show(runAt("r1", "working"));
    answerWith((read) => (read.kinds.length === 1 ? reply(read) : undefined));
    await append("r1");
    expect(screen.getByText("Held")).toBeInTheDocument();
    answerWith(null);
    put("r1", "working", 1, one("Next"));
    await append("r1");
    expect(screen.getByText("Next")).toBeInTheDocument();
  });

  it("RTL-FR-COWN: a read that returns what is shown renders nothing again", async () => {
    put("r1", "working", 1, one("Held", { now: "Writing" }));
    const commits = vi.fn();
    render(<Profiler id="timeline" onRender={commits}>{timelineOf(runAt("r1", "working"))}</Profiler>);
    await screen.findByText("Held");
    await screen.findByText("Writing");
    const before = commits.mock.calls.length;
    for (let at = 0; at < 20; at += 1) await append("r1");
    // React can render once more for each held value before it sees that nothing
    // changed. A view that took each read would commit for each of the twenty.
    expect(commits.mock.calls.length - before).toBeLessThanOrEqual(2);
  });

  it("RTL-FR-BJWX: the now line and the reason of a revision are plain text", async () => {
    put("r1", "working", 1, one("A", { revision: 2, planChange: "<b>why</b>", now: "<i>now</i>" }));
    const { container } = await show(runAt("r1", "working"));
    expect(screen.getByText("<i>now</i>")).toBeInTheDocument();
    expect(screen.getByTestId("run-timeline-revision")).toHaveTextContent("<b>why</b>");
    expect(container.querySelector("b, i")).toBeNull();
  });

  it("RTL-FR-COWN, GRU-FR-NPQY: the now line keeps its text when the active step moves", async () => {
    const held = (first: "in_progress" | "done", next: "pending" | "in_progress") =>
      steps([milestone("One", first), milestone("Two", next)]);
    put("r1", "working", 1, held("in_progress", "pending"));
    put("r1", "working", 1, "Writing the queue", { kind: "message" });
    await show(runAt("r1", "working"));
    expect(screen.getByText("One").closest("li")).toContainElement(
      screen.getByTestId("graduation-progress"),
    );
    // The line's own read is still out when the step moves.
    const out = deferred();
    answerWith((read) => (read.kinds.length > 1 ? out.page : undefined));
    put("r1", "working", 1, held("done", "in_progress"));
    await append("r1");
    expect(screen.getByText("Two").closest("li")).toContainElement(
      screen.getByText("Writing the queue"),
    );
  });
});

describe("the revision of the steps", () => {
  const lock = steps([milestone("Settle", "in_progress", item("Lock", "pending"))]);
  const queue = (over = {}) =>
    steps([milestone("Settle", "in_progress", item("Queue", "pending"))], { revision: 2, ...over });

  it("RTL-FR-WLNG, RTL-FR-MMTM, RTL-FR-EUKG: one read of 20 for each revision gives the marks and the reason", async () => {
    put("r1", "working", 1, lock);
    put("r1", "working", 1, queue({ planChange: "The lock is slow." }));
    // The next snapshot of the same revision holds no reason.
    put("r1", "working", 1, queue());
    await show(runAt("r1", "working"));
    expect(screen.getByTestId("run-timeline-revision")).toHaveTextContent("Revision 2: The lock is slow.");
    expect(screen.getByText("Queue").closest("li")).toHaveTextContent("new in revision 2");
    expect(screen.getByText("Lock").closest("li")).toHaveTextContent("dropped in revision 2");
    const wide = () => stepReads().filter((read) => read.limit === 20);
    expect(wide()).toHaveLength(1);

    put("r1", "working", 1, queue({ now: "Writing" }));
    await append("r1");
    expect(wide()).toHaveLength(1);
    put("r1", "working", 1, queue({ revision: 3 }));
    await append("r1");
    expect(wide()).toHaveLength(2);
    // The marks compare with the newest earlier revision, not with the first.
    expect(screen.queryByText("Lock")).toBeNull();
    expect(screen.queryByText(/new in revision/)).toBeNull();
  });

  it("RTL-FR-WLNG: the first revision needs no such read", async () => {
    put("r1", "working", 1, lock);
    await show(runAt("r1", "working"));
    expect(stepReads().every((read) => read.limit === 1)).toBe(true);
    expect(screen.queryByTestId("run-timeline-revision")).toBeNull();
  });

  it("RTL-FR-COWN: where that read fails, the steps show with no mark", async () => {
    put("r1", "working", 1, queue());
    answerWith((read) => (read.limit === 20 ? Promise.reject(new Error("x")) : undefined));
    await show(runAt("r1", "working"));
    expect(screen.getByText("Queue")).toBeInTheDocument();
    expect(screen.getByTestId("run-timeline-revision")).toHaveTextContent(/^Revision 2$/);
    expect(screen.queryByText("new in revision 2")).toBeNull();
  });
});

describe("an earlier pass", () => {
  const toggle = () =>
    within(screen.getByTestId("run-timeline-pass-1")).getByRole("button", { name: /^Pass 1/ });

  it("RTL-FR-WLNG, RTL-FR-COWN: a read that failed is made again when the author opens the pass again", async () => {
    put("r1", "working", 1, steps([milestone("Past step", "done")]));
    await show(runAt("r1", "working", [revised(1), second]));
    answerWith((read) => (read.pass.pass === 1 ? Promise.reject(new Error("x")) : undefined));
    await userEvent.click(toggle());
    expect(screen.queryByText("Past step")).toBeNull();
    answerWith(null);
    await userEvent.click(toggle());
    await userEvent.click(toggle());
    expect(await screen.findByText("Past step")).toBeInTheDocument();
  });

  it("RTL-FR-PEZC: a box of the strip opens its pass and brings it into view", async () => {
    await show(runAt("r1", "working", [revised(1), second]));
    await userEvent.click(screen.getByTestId("run-strip-pass-1"));
    expect(toggle()).toHaveAttribute("aria-expanded", "true");
    expect(scrolled).toHaveBeenLastCalledWith("entry-1");
    await userEvent.click(screen.getByTestId("run-strip-pass-2"));
    expect(scrolled).toHaveBeenLastCalledWith("entry-2-work");
    // It opens: it never folds what is open.
    await userEvent.click(screen.getByTestId("run-strip-pass-1"));
    expect(toggle()).toHaveAttribute("aria-expanded", "true");
  });

  it("RTL-FR-LILR: a ledger row goes to the first item that addresses its finding, and opens what hides it", async () => {
    put(
      "r1",
      "working",
      2,
      steps([milestone("Settle", "done", item("Fix it", "done", "R1.1")), milestone("Check", "in_progress")]),
    );
    await show(
      runAt("r1", "working", [revised(1, ["R1.1", "R1.2"]), second], {
        checkpoint: { findings: [entry("R1.1"), entry("R1.2")] },
      }),
    );
    expect(screen.queryByText("Fix it")).toBeNull();
    await userEvent.click(screen.getByTestId("run-finding-R1.1"));
    expect(screen.getByText("Fix it")).toBeInTheDocument();
    expect(scrolled).toHaveBeenLastCalledWith("step-2-0-0");

    // The author folds it, and asks for it again.
    await userEvent.click(screen.getByRole("button", { name: /Settle/ }));
    expect(screen.queryByText("Fix it")).toBeNull();
    scrolled.mockClear();
    await userEvent.click(screen.getByTestId("run-finding-R1.1"));
    expect(screen.getByText("Fix it")).toBeInTheDocument();
    expect(scrolled).toHaveBeenCalledWith("step-2-0-0");

    // No item addresses this one, so its row goes to the review that raised it.
    await userEvent.click(screen.getByTestId("run-finding-R1.2"));
    expect(toggle()).toHaveAttribute("aria-expanded", "true");
    expect(scrolled).toHaveBeenLastCalledWith("entry-1-review");
  });
});

describe("the ledgers beside the timeline", () => {
  it("RTL-FR-FZZP, RTL-FR-ATYO: the steps of the work turn give the state of an open finding, and no log gives a finding", async () => {
    put("r1", "working", 2, steps([milestone("Settle", "in_progress", item("Fix", "in_progress", "R1.1", "R9.9"))]));
    await show(
      runAt("r1", "working", [revised(1, ["R1.1"]), second], {
        checkpoint: { findings: [entry("R1.1")] },
      }),
    );
    expect(screen.getByTestId("run-finding-R1.1")).toHaveTextContent("fixing");
    expect(screen.queryByTestId("run-finding-R9.9")).toBeNull();
  });

  it("RTL-FR-XUCR: a settled conflict stays settled after a review asked for a revision", async () => {
    put("m1", "working", 1, steps([milestone("Join", "done", item("Join both", "done", "C1"))]));
    await show(
      makeMergeRun("m1", "awaiting_author", {
        observability: makeObservability({ currentStage: "review", passes: [revised(1, ["R1.1"])] }),
      }),
    );
    expect(screen.getByTestId("run-conflict-C1")).toHaveTextContent("settled");
  });

  it("RTL-FR-LNPK, RTL-FR-ZMDL: the strip counts the re-checks of a review, and none of a protocol agent", async () => {
    const passes = [revised(1, ["R1.1", "R1.2"]), second];
    const checkpoint = { findings: [entry("R1.1"), entry("R1.2")] };
    put("r1", "review", 2, steps([milestone("Re-check", "in_progress", item("A", "done", "R1.1"))]));
    await show(runAt("r1", "reviewing", passes, { checkpoint }));
    expect(screen.getByTestId("run-strip-pass-2")).toHaveTextContent("review 1/2 checked");
    cleanup();
    await show(
      runAt("r1", "reviewing", passes, {
        checkpoint,
        liveTurn: { backend: { kind: "protocol" } } as never,
      }),
    );
    expect(screen.getByTestId("run-strip-pass-2")).toHaveTextContent("review working");
  });
});

describe("the question of a run", () => {
  const card = () => screen.getByTestId("run-timeline-question");
  const asks = (origin: "work" | "review", over: RunOverrides = {}) =>
    runAt("r1", "awaiting_author", [revised(1), second], {
      escalation: makeEscalation({ origin, raisedAt: "2026-09-06T09:15:00Z" }),
      ...over,
    });
  const question = <p>The form</p>;

  beforeEach(() => {
    // Date alone: the clicks of a test need the real timers.
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-09-06T09:18:00Z"));
  });

  it("RTL-FR-HJEI, RTL-FR-NXED: it stands at the item the turn worked on, once, and no step works", async () => {
    put(
      "r1",
      "working",
      2,
      steps([
        milestone("Read", "done"),
        milestone("Settle", "in_progress", item("Lock", "done"), item("Gate", "in_progress"), item("Test", "pending")),
      ]),
    );
    const { container } = await show(asks("work"), { question });
    const at = screen.getByText("Gate").closest("li")!;
    expect(at).toContainElement(card());
    expect(screen.getAllByText("The form")).toHaveLength(1);
    expect(at).toHaveAttribute("data-state", "asked");
    expect(at).toHaveTextContent("asked here: Gateasked here3 min");
    expect(screen.getByText("Test").closest("li")).toHaveTextContent("not started");
    expect(screen.getByText("Settle").closest("li")).toHaveAttribute("data-state", "not_finished");
    expect(container.querySelector(".dot--live")).toBeNull();
    // The step says the time, so its phase does not.
    expect(screen.getByTestId("run-timeline-work").querySelector(".run-tl__head")).not.toHaveTextContent("ago");
  });

  it("RTL-FR-HJEI: with no active item it stands at the active milestone", async () => {
    put("r1", "working", 2, steps([milestone("Settle", "in_progress", item("Lock", "done")), milestone("Check", "pending")]));
    await show(asks("work"), { question });
    const at = screen.getByText("Settle").closest("li")!;
    expect(at).toContainElement(card());
    expect(at).toHaveAttribute("data-state", "asked");
    // RTL-FR-WUSB: its one item is done, and it is open all the same.
    expect(screen.getByText("Lock")).toBeInTheDocument();
  });

  it.each([
    ["the turn gave no steps", null],
    ["no step was active", steps([milestone("Settle", "done")])],
  ])("RTL-FR-HJEI, RTL-FR-NXED: where %s it stands at the phase, with the time", async (_label, held) => {
    if (held) put("r1", "working", 2, held);
    await show(asks("work"), { question });
    const work = screen.getByTestId("run-timeline-work");
    expect(work).toContainElement(card());
    expect(card().closest("[data-testid='run-timeline-milestone']")).toBeNull();
    expect(work).toHaveTextContent("waiting for youasked 3 min ago");
  });

  it("RTL-FR-HJEI, RTL-FR-OWMG: the question of a review stands at the step of the review turn", async () => {
    put("r1", "working", 2, steps([milestone("Work step", "in_progress")]));
    put("r1", "review", 2, steps([milestone("Re-check", "in_progress", item("Look at the gate", "in_progress"))]));
    await show(asks("review"), { question });
    expect(screen.getByText("Look at the gate").closest("li")).toContainElement(card());
    expect(screen.getByTestId("run-timeline-work")).not.toContainElement(card());
    expect(screen.getAllByText("The form")).toHaveLength(1);
  });

  it("RTL-FR-HJEI: a review that gave no steps holds the question itself", async () => {
    await show(asks("review"), { question });
    expect(screen.getByTestId("run-timeline-review")).toContainElement(card());
    expect(screen.getByTestId("run-timeline-review")).toHaveTextContent("asked 3 min ago");
  });

  it("RTL-FR-WUSB: the milestone that holds the question cannot be folded over it", async () => {
    put("r1", "working", 2, steps([milestone("Settle", "in_progress", item("Gate", "in_progress"))]));
    const { change } = await show(asks("work"), { question });
    const head = screen.getByRole("button", { name: /Settle/ });
    await userEvent.click(head);
    expect(head).toHaveAttribute("aria-expanded", "true");
    expect(card()).toBeInTheDocument();
    // The press has no effect later either: the step that goes on stays in view.
    await change(runAt("r1", "working", [revised(1), second]), { question: null });
    expect(screen.getByText("Gate")).toBeInTheDocument();
  });

  it("RTL-FR-WUSB: a long list shows the milestone that holds the question, also where it is marked done", async () => {
    put(
      "r1",
      "working",
      2,
      steps([
        milestone("First", "done"),
        milestone("Settle", "done", item("Gate", "in_progress")),
        ...Array.from({ length: 7 }, (_, at) => milestone(`Later ${at}`, "pending")),
      ]),
    );
    await show(asks("work"), { question });
    expect(screen.getByText("Gate").closest("li")).toContainElement(card());
    expect(screen.queryByText("First")).toBeNull();
  });

  it("RTL-FR-WUSB: a card that the author entered before the steps were read keeps its place, its focus and its text", async () => {
    const out = deferred();
    answerWith((read) => (read.phaseId === "working" && read.limit === 1 ? out.page : undefined));
    put("r1", "working", 2, steps([milestone("Settle", "in_progress")]));
    await show(asks("work"), { question: <input aria-label="Answer" /> });
    const field = screen.getByRole("textbox", { name: "Answer" });
    await userEvent.type(field, "Keep it");
    await out.settle(pageOf(stepReads()[0]));
    expect(screen.getByText("Settle")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Answer" })).toBe(field);
    expect(field).toHaveFocus();
    expect(field).toHaveValue("Keep it");
  });

  it("RTL-FR-HJEI, RTL-FR-COWN: a failed read of the steps leaves the question at its phase", async () => {
    answerWith((read) => (read.kinds.length === 1 ? Promise.reject(new Error("x")) : undefined));
    await show(asks("work"), { question });
    expect(screen.getByTestId("run-timeline-work")).toContainElement(card());
  });

  it("RTL-FR-NXED: a question with no readable time states none", async () => {
    await show(asks("work", { escalation: makeEscalation({ raisedAt: "" }) }), { question });
    expect(screen.getByTestId("run-timeline-work")).not.toHaveTextContent("ago");
    expect(card()).toBeInTheDocument();
  });

  it("RTL-FR-NKIR: the line beside the timeline and the box of the strip bring the question into view", async () => {
    const two = makeEscalation({ origin: "work" });
    two.questions = [two.questions[0], { ...two.questions[0], position: 2 }];
    const { container } = await show(asks("work", { escalation: two }), {
      question,
      side: <p>Paths</p>,
      escalations: <p>Escalations</p>,
    });
    const line = screen.getByRole("button", { name: "Question open. Which unit should paging move by?. and 1 other" });
    const side = [...container.querySelector(".run-timeline__side")!.children];
    expect(side.map((part) => part.textContent)).toEqual([
      "Paths",
      "Which unit should paging move by?and 1 other",
      "Escalations",
    ]);
    await userEvent.click(line);
    expect(scrolled).toHaveBeenLastCalledWith("question");
    scrolled.mockClear();
    await userEvent.click(screen.getByTestId("run-strip-pass-2"));
    expect(scrolled).toHaveBeenLastCalledWith("question");
  });

  it("RTL-FR-HJEI, RTL-FR-BEPU, GRU-FR-TWVA: a turn that waits for the answer shows it at its step, and no now line", async () => {
    const tool = makeEscalation({ origin: "work", route: "tool", raisedAt: "2026-09-06T09:15:00Z" });
    const field = <input aria-label="Answer" />;
    put(
      "r1",
      "working",
      2,
      steps([milestone("Settle", "in_progress", item("Gate", "in_progress"), item("Test", "pending"))]),
    );
    put("r1", "working", 2, "Writing the gate", { kind: "message" });
    const live = runAt("r1", "working", [revised(1), second], { escalation: tool });
    const { change } = await show(live, { question: field });
    const gate = () => screen.getByText("Gate").closest("li")!;
    expect(gate()).toContainElement(card());
    expect(gate()).toHaveTextContent("asked here3 min");
    // The turn has not ended, so what comes after still waits.
    expect(screen.getByText("Test").closest("li")).toHaveTextContent("waiting: Test");
    expect(screen.queryByTestId("graduation-progress")).toBeNull();
    expect(screen.getByTestId("run-strip-pass-2")).toHaveTextContent("question open");

    // The wait ends and the run comes to rest on the same question.
    const answer = screen.getByRole("textbox", { name: "Answer" });
    await userEvent.type(answer, "Keep");
    await change({ ...live, state: "awaiting_author" }, { question: field });
    expect(screen.getByRole("textbox", { name: "Answer" })).toBe(answer);
    expect(answer).toHaveFocus();
    expect(screen.getByText("Test").closest("li")).toHaveTextContent("not started");
  });

  it("RTL-FR-HJEI, RTL-FR-THRT, GRU-FR-TWVA: a review that waits shows it at its step, and goes on after the answer", async () => {
    put("r1", "review", 2, steps([milestone("Re-check", "in_progress", item("Look at the gate", "in_progress"))]));
    const live = runAt("r1", "reviewing", [revised(1), second], {
      escalation: makeEscalation({ origin: "review", route: "tool" }),
    });
    const { change } = await show(live, { question });
    expect(screen.getByText("Look at the gate").closest("li")).toContainElement(card());
    await change({ ...live, escalation: null }, { question: null });
    expect(screen.queryByTestId("run-timeline-question")).toBeNull();
    expect(screen.getByTestId("run-timeline-verdict-pending")).toBeInTheDocument();
  });

  it("RTL-FR-THRT: after the answer the card and the line go", async () => {
    const { change } = await show(asks("work"), { question });
    await change(runAt("r1", "working", [revised(1), second]), { question: null });
    expect(screen.queryByTestId("run-timeline-question")).toBeNull();
    expect(screen.queryByTestId("run-open-question")).toBeNull();
  });

  it("RTL-FR-HJEI: a run that waits for another reason has no card", async () => {
    await show(runAt("r1", "awaiting_author", [revised(1)]), { question });
    expect(screen.queryByTestId("run-timeline-question")).toBeNull();
    expect(screen.queryByTestId("run-open-question")).toBeNull();
  });
});

describe("another run", () => {
  it("RTL-FR-DMRK: a read of the run before that settles late draws nothing in this one", async () => {
    const late = deferred();
    answerWith((read) => (read.runId === "a" ? late.page : undefined));
    put("b", "working", 1, one("Step of B"));
    const { change } = await show(runAt("a", "working"));
    await change(runAt("b", "working"));
    expect(screen.getByText("Step of B")).toBeInTheDocument();
    put("a", "working", 1, one("Step of A"));
    await late.settle(pageOf(stepReads()[0]));
    expect(screen.queryByText("Step of A")).toBeNull();
    expect(screen.getAllByTestId("run-timeline")).toHaveLength(1);
    expect(screen.getAllByTestId("run-timeline-milestone")).toHaveLength(1);
  });

  it("RTL-FR-DMRK: however often the selection moves, one run is drawn, with its passes folded", async () => {
    const run = (id: string) => runAt(id, "working", [revised(1), second]);
    for (const id of ["a", "b"]) put(id, "working", 2, one(`Step of ${id}`));
    const { change } = await show(run("a"));
    await userEvent.click(screen.getByTestId("run-strip-pass-1"));
    for (const id of ["b", "a", "b", "a"]) {
      await change(run(id));
      await append(id);
      expect(screen.getAllByTestId("run-timeline-milestone")).toHaveLength(1);
      expect(screen.getByText(`Step of ${id}`)).toBeInTheDocument();
    }
    expect(
      within(screen.getByTestId("run-timeline-pass-1")).getByRole("button", { name: /^Pass 1/ }),
    ).toHaveAttribute("aria-expanded", "false");
  });
});

describe("the times", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-09-06T09:08:00Z"));
  });

  it("RTL-FR-QAMA, RTL-FR-NTFC: while a turn works, the times advance once a minute with no read", async () => {
    put("r1", "working", 1, one("Held"), { at: "2026-09-06T09:04:00Z" });
    await show(runAt("r1", "working"));
    const work = screen.getByTestId("run-timeline-work");
    expect(work).toHaveTextContent("updated 4 min ago");
    const reads = invoked.mock.calls.length;
    await act(async () => vi.advanceTimersByTimeAsync(59_000));
    expect(work).toHaveTextContent("updated 4 min ago");
    await act(async () => vi.advanceTimersByTimeAsync(1_000));
    expect(work).toHaveTextContent("updated 5 min ago");
    expect(invoked.mock.calls.length).toBe(reads);
  });

  it("RTL-FR-QAMA, RTL-FR-NXED: while a question waits, its time advances with no read", async () => {
    await show(
      runAt("r1", "awaiting_author", undefined, {
        escalation: makeEscalation({ raisedAt: "2026-09-06T09:05:00Z" }),
      }),
    );
    const work = screen.getByTestId("run-timeline-work");
    expect(work).toHaveTextContent("asked 3 min ago");
    const reads = invoked.mock.calls.length;
    await act(async () => vi.advanceTimersByTimeAsync(60_000));
    expect(work).toHaveTextContent("asked 4 min ago");
    expect(invoked.mock.calls.length).toBe(reads);
  });

  it("RTL-FR-QAMA, RTL-FR-NTFC: a run whose turn ended keeps no timer and states no such time", async () => {
    put("r1", "working", 1, one("Held"));
    await show(runAt("r1", "interrupted"));
    expect(screen.getByTestId("run-timeline-work")).not.toHaveTextContent("updated");
    expect(vi.getTimerCount()).toBe(0);
  });
});

interface LogLine {
  level: string;
  message: string;
  fields: Record<string, unknown>;
}

describe("the log", () => {
  it("RTL-FR-STKO: an opened pass and a failed read are debug records with no text of the run", async () => {
    put("r1", "working", 2, one("Secret title"));
    await show(
      runAt("r1", "working", [revised(1, ["R1.1"]), second], {
        checkpoint: { findings: [entry("R1.1")] },
      }),
    );
    answerWith(() => Promise.reject(new Error("/Users/x/secret")));
    await userEvent.click(screen.getByTestId("run-strip-pass-1"));
    await append("r1");
    flushLogs();
    const held = invoked.mock.calls
      .filter(([command]) => command === "append_log_records")
      .flatMap(([, args]) => (args as { records: LogLine[] }).records);
    expect(held.map((record) => record.message)).toEqual(
      expect.arrayContaining([
        "a pass was opened",
        "the steps of an earlier pass could not be read",
        "a run's steps could not be read",
      ]),
    );
    expect(held.every((record) => record.level === "DEBUG")).toBe(true);
    const fields = (message: string) => held.find((record) => record.message === message)?.fields;
    expect(fields("a pass was opened")).toEqual({ runId: "r1", phaseId: "working", pass: 1 });
    expect(fields("the steps of an earlier pass could not be read")).toEqual({
      runId: "r1",
      phaseId: "working",
      pass: 1,
    });
    expect(fields("a run's steps could not be read")).toEqual({
      runId: "r1",
      phaseId: "working",
      pass: 2,
      cause: "read_failed",
    });
    expect(JSON.stringify(held)).not.toMatch(/secret|R1\.1|Finding/i);
  });
});
