import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { makeCallRow, makeLogRow, makeOutline, makeRowPage } from "../../test/graduationFixtures";
import {
  draw,
  installLogBackend,
  measure,
  scrollTo,
  workingRun,
  type LogBackend,
} from "../../test/graduationLogWindowHarness";
import type { GraduationLogOutline, GraduationLogStep } from "../../types";
import { REACH_LIMIT } from "./useLogScope";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

let backend: LogBackend;
/** What the window scrolled to, by its anchor. jsdom has no scroll of its own. */
let broughtIn: string[];

beforeEach(() => {
  backend = installLogBackend();
  broughtIn = [];
  Element.prototype.scrollIntoView = function (this: Element) {
    broughtIn.push((this as HTMLElement).dataset.anchor ?? "");
  };
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

const step = (title: string | null, over: Partial<GraduationLogStep> = {}): GraduationLogStep => ({
  title,
  status: "done",
  callCount: 1,
  durationMs: 130_000,
  activeSince: null,
  firstSequence: null,
  ...over,
});

/** Three steps: one that is done, one that is active, and one that waits. */
function planned(over: Partial<GraduationLogOutline> = {}): GraduationLogOutline {
  return makeOutline({
    startedAt: "2026-09-06T09:00:00Z",
    endedAt: "2026-09-06T09:10:00Z",
    steps: [
      step("Inspect", { firstSequence: 1, callCount: 4 }),
      step("Check", {
        status: "in_progress",
        durationMs: 0,
        activeSince: "2026-09-06T09:05:00Z",
        firstSequence: 3,
      }),
      step("Record", { status: "pending", callCount: 0, durationMs: 0 }),
    ],
    spans: [
      {
        sequence: 2,
        step: "Inspect",
        tool: "Bash",
        title: "List the paths",
        target: "git diff",
        outcome: "failed",
        startedAt: "2026-09-06T09:00:00Z",
        endedAt: "2026-09-06T09:04:00Z",
      },
    ],
    ...over,
  });
}

const ROWS = [
  makeLogRow(1, "Reading.", { step: "Inspect" }),
  makeCallRow(2, { title: "List the paths", outcome: "failed", exitCode: 1 }, { step: "Inspect" }),
  makeLogRow(3, "Checking.", { step: "Check" }),
];

/** A run that works in the last pass of the phase, so its steps are live. */
const liveRun = () => workingRun({ state: "working" });

async function open(outline = planned(), rows = ROWS) {
  backend.outline = () => outline;
  backend.answer = () => makeRowPage({ status: "available", rows });
  const view = draw({ run: liveRun() });
  await screen.findAllByTestId("glw-step");
  return view;
}

const groups = () => screen.getAllByTestId("glw-step");
const header = (name: RegExp) =>
  within(screen.getByTestId("glw-viewport")).getByRole("button", { name });
const isOpen = (name: RegExp) => header(name).getAttribute("aria-expanded") === "true";

describe("the steps of the log", () => {
  it("GLW-FR-YFXO, GLW-FR-NBJD: each step is a group with its state, its calls and its time, and the active one is open", async () => {
    await open();
    expect(groups().map((g) => g.getAttribute("aria-label"))).toEqual(["Inspect", "Check", "Record"]);
    expect(groups()[0]).toHaveTextContent("Inspectdone4 calls2m 10s");
    expect(groups()[1]).toHaveTextContent("active");
    expect(groups()[2]).toHaveTextContent("waiting");
    expect([isOpen(/^Inspect/), isOpen(/^Check/)]).toEqual([false, true]);
    expect(screen.getByText("Checking.")).toBeInTheDocument();
    expect(screen.queryByText("Reading.")).toBeNull();
    // A step that has not started has no control to open it.
    expect(within(groups()[2]).queryByRole("button")).toBeNull();
  });

  it("GLW-FR-NBJD: the author opens and closes a step, and it stays as set when another one becomes active", async () => {
    let outline = planned();
    backend.outline = () => outline;
    backend.answer = () => makeRowPage({ status: "available", rows: ROWS });
    draw({ run: liveRun() });
    await screen.findByText("Checking.");
    await userEvent.click(header(/^Inspect/));
    expect(screen.getByText("Reading.")).toBeInTheDocument();

    const steps = planned().steps;
    outline = planned({
      steps: [
        steps[0],
        { ...steps[1], status: "done", activeSince: null, durationMs: 5000 },
        { ...steps[2], status: "in_progress", activeSince: "2026-09-06T09:09:00Z", firstSequence: 4 },
      ],
    });
    await backend.appended({ runId: "r1", stream: "activity", latestSequence: 4 });
    await waitFor(() => expect(isOpen(/^Record/)).toBe(true));
    expect([isOpen(/^Inspect/), isOpen(/^Check/)]).toEqual([true, false]);
    await userEvent.click(header(/^Inspect/));
    expect(isOpen(/^Inspect/)).toBe(false);
  });

  it("GLW-FR-NBJD, GLW-FR-KTWX: without follow, a step that becomes active opens and closes nothing", async () => {
    let outline = planned();
    backend.outline = () => outline;
    backend.answer = () => makeRowPage({ status: "available", rows: ROWS });
    draw({ run: liveRun() });
    await screen.findByText("Checking.");
    const viewport = screen.getByTestId("glw-viewport");
    measure(viewport, { height: 500 });
    act(() => scrollTo(viewport, 100));
    expect(viewport).toHaveAttribute("data-following", "false");
    const steps = planned().steps;
    outline = planned({
      steps: [steps[0], { ...steps[1], status: "done", activeSince: null }, { ...steps[2], status: "in_progress", activeSince: "2026-09-06T09:09:00Z", firstSequence: 4 }],
    });
    await backend.appended({ runId: "r1", stream: "activity", latestSequence: 4 });
    await waitFor(() => expect(groups()[2]).toHaveTextContent("active"));
    expect([isOpen(/^Check/), isOpen(/^Record/)]).toEqual([true, false]);
    await userEvent.click(screen.getByTestId("glw-follow"));
    await waitFor(() => expect(isOpen(/^Record/)).toBe(true));
  });

  it("GLW-FR-ENAT: rows from before the plan have a group of their own, and a log with no plan has none", async () => {
    await open(planned({ steps: [step(null, { firstSequence: 1 }), ...planned().steps] }), [
      makeLogRow(1, "Looking."),
      ...ROWS.slice(1),
    ]);
    expect(groups()[0]).toHaveTextContent(/^Before the first step/);
    cleanup();
    backend.outline = () => makeOutline();
    draw({ run: liveRun() });
    expect(await screen.findByText("Checking.")).toBeInTheDocument();
    expect(screen.queryByTestId("glw-step")).toBeNull();
  });

  it("GLW-FR-SQVR: a read of the outline that fails leaves the rows readable and the outline as it was", async () => {
    let fail = true;
    backend.outline = () => {
      if (fail) throw new Error("no_project_open");
      return planned();
    };
    backend.answer = () => makeRowPage({ status: "available", rows: ROWS });
    draw({ run: liveRun() });
    expect(await screen.findByText("Reading.")).toBeInTheDocument();
    fail = false;
    await backend.appended({ runId: "r1", stream: "activity", latestSequence: 4 });
    await screen.findAllByTestId("glw-step");
    fail = true;
    const reads = backend.calls("read_graduation_log_outline").length;
    await backend.appended({ runId: "r1", stream: "activity", latestSequence: 5 });
    await waitFor(() =>
      expect(backend.calls("read_graduation_log_outline").length).toBeGreaterThan(reads),
    );
    expect(groups()).toHaveLength(3);
  });

  it("GLW-FR-SQVR: at most one read of the outline runs, and a growth during it asks for one more", async () => {
    const releases: Array<(outline: GraduationLogOutline) => void> = [];
    backend.outline = () => new Promise((resolve) => releases.push(resolve));
    backend.answer = () => makeRowPage({ status: "available", rows: ROWS });
    draw({ run: liveRun() });
    await screen.findByText("Reading.");
    for (const latestSequence of [4, 5, 6]) {
      await backend.appended({ runId: "r1", stream: "activity", latestSequence });
    }
    expect(releases).toHaveLength(1);
    await act(async () => releases[0](planned()));
    await waitFor(() => expect(releases).toHaveLength(2));
    await act(async () => releases[1](planned()));
    expect(releases).toHaveLength(2);
  });
});

describe("the steps in the pass list and the time strip", () => {
  it("GLW-FR-SIFJ: a step of the selected pass opens its group, comes into view, and releases follow", async () => {
    await open();
    const list = screen.getByRole("list", { name: "Steps of Pass 2" });
    const names = within(list).getAllByRole("button").map((b) => b.getAttribute("aria-label"));
    expect(names).toEqual(["Inspect, done, 2m", "Check, active", "Record, waiting"]);
    expect(within(list).getByRole("button", { name: /^Record/ })).toBeDisabled();
    await userEvent.click(within(list).getByRole("button", { name: /^Inspect/ }));
    await waitFor(() => expect(broughtIn).toEqual(["step-Inspect"]));
    expect(isOpen(/^Inspect/)).toBe(true);
    expect(header(/^Inspect/)).toHaveFocus();
    expect(screen.getByTestId("glw-viewport")).toHaveAttribute("data-following", "false");
  });

  it("GLW-FR-CKGK, GLW-FR-HSFF: a block of the strip names its call and brings its row into view", async () => {
    await open();
    const strip = screen.getByRole("group", { name: "Where the time went" });
    const block = within(strip).getByRole("button", { name: "List the paths, failed, 4m" });
    expect(block).toHaveAttribute("data-outcome", "failed");
    await userEvent.click(block);
    await waitFor(() => expect(broughtIn).toEqual(["row-2"]));
    expect(isOpen(/^Inspect/)).toBe(true);
    expect(screen.getByRole("button", { name: /List the paths/, expanded: false })).toHaveFocus();
  });

  it("GLW-FR-ALGO, GLW-FR-ZPUH: a place that is not held is read page by page until it is there", async () => {
    const older = (sequence: number) => ({
      oldestReached: false,
      olderCursor: { runId: "r1", stream: "activity" as const, direction: "before" as const, sequence },
    });
    backend.outline = () => planned();
    backend.answer = (args) => {
      const cursor = args.cursor as { sequence: number } | null;
      if (!cursor) {
        return makeRowPage({ status: "available", rows: [makeLogRow(9, "Newest.", { step: "Check" })], ...older(9) });
      }
      return cursor.sequence === 9
        ? makeRowPage({ status: "available", rows: [makeLogRow(3, "Checking.", { step: "Check" })], ...older(3) })
        : makeRowPage({ status: "available", rows: ROWS.slice(0, 2) });
    };
    draw({ run: liveRun() });
    await screen.findByText("Newest.");
    expect(groups()[1]).toHaveTextContent("Earlier rows of this step are not read yet.");
    await userEvent.click(screen.getByRole("button", { name: /^List the paths, failed/ }));
    await waitFor(() => expect(broughtIn).toEqual(["row-2"]));
    const cursored = backend.reads().filter((read) => read.cursor);
    expect(cursored.map((read) => read.limit)).toEqual([REACH_LIMIT, REACH_LIMIT]);
  });

  it("GLW-FR-HSFF, GLW-FR-SGIN: a block opens its place in the whole log also from a narrowed one", async () => {
    backend.outline = () => planned();
    backend.answer = (args) =>
      makeRowPage({ status: "available", rows: args.filter === "messages" ? [ROWS[2]] : ROWS });
    draw({ run: liveRun() });
    await screen.findAllByTestId("glw-step");
    await userEvent.click(screen.getByRole("button", { name: "Messages" }));
    await waitFor(() => expect(groups()).toHaveLength(1));
    await userEvent.click(screen.getByRole("button", { name: /^List the paths, failed/ }));
    await waitFor(() => expect(broughtIn).toEqual(["row-2"]));
    expect(screen.getByRole("button", { name: "All" })).toHaveAttribute("aria-pressed", "true");
  });
});

describe("the time strip of a turn that goes on", () => {
  it("GLW-FR-QMRV, GLW-FR-HSFF: a block keeps the focus while the time advances, and the strip ends now", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    vi.setSystemTime(Date.parse("2026-09-06T09:10:00Z"));
    backend.outline = () => planned();
    backend.answer = () => makeRowPage({ status: "available", rows: ROWS });
    draw({ run: liveRun() });
    const block = await screen.findByRole("button", { name: /^List the paths, failed/ });
    block.focus();
    const left = block.style.width;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(120_000);
    });
    expect(block.style.width).not.toBe(left);
    expect(block).toHaveFocus();
    expect(screen.getByTestId("glw-strip")).toHaveTextContent(/now \d{2}:12$/);
  });

  it("GLW-FR-HSFF: the strip of a pass that is over ends with its last record", async () => {
    await open(planned({ live: false }));
    expect(screen.getByTestId("glw-strip")).toHaveTextContent(/\d{2}:00\d{2}:10$/);
  });
});

describe("the reader's place", () => {
  /**
   * Rows of 20px and headers of 36px, in the order in which they stand. A row
   * holds the rows of its subagent, under its own 20px.
   */
  function layOut(viewport: HTMLElement) {
    const anchors = () => [...viewport.querySelectorAll<HTMLElement>("[data-anchor]")];
    const height = (node: HTMLElement) => (node.dataset.anchor?.startsWith("row-") ? 20 : 36);
    const total = () => anchors().reduce((sum, node) => sum + height(node), 0);
    const rect = (top: number, size: number) => ({ top, bottom: top + size, height: size }) as DOMRect;
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      if (this === viewport) return rect(0, 100);
      let top = -viewport.scrollTop;
      for (const node of anchors()) {
        const inside = [...node.querySelectorAll<HTMLElement>("[data-anchor]")];
        if (node === this) return rect(top, inside.reduce((sum, row) => sum + height(row), height(node)));
        top += height(node);
      }
      return rect(0, 0);
    });
    measure(viewport, { height: total });
    return (anchor: string) =>
      anchors().find((node) => node.dataset.anchor === anchor)?.getBoundingClientRect().top;
  }
  const many = (from: number, to: number, stepOf: (n: number) => string) =>
    Array.from({ length: to - from + 1 }, (_, n) => makeLogRow(from + n, `m${from + n}`, { step: stepOf(from + n) }));

  afterEach(() => vi.restoreAllMocks());

  it("GLW-FR-NBJD, GLW-FR-TCQP, GLW-FR-KTWX: a step that the author opens stays where it is, and releases follow", async () => {
    await open(planned(), [...many(1, 9, () => "Inspect"), ...many(10, 20, () => "Check")]);
    const viewport = screen.getByTestId("glw-viewport");
    const topOf = layOut(viewport);
    act(() => scrollTo(viewport, 0));
    await userEvent.click(screen.getByTestId("glw-follow"));
    expect(viewport).toHaveAttribute("data-following", "true");
    const before = topOf("step-Inspect");
    await userEvent.click(header(/^Inspect/));
    expect(topOf("step-Inspect")).toBe(before);
    expect(viewport).toHaveAttribute("data-following", "false");
  });

  it("GLW-FR-KEXN: clearing the search and the filter brings the reader back to the row they were at", async () => {
    const rows = many(1, 40, () => "Check");
    backend.outline = () => planned();
    backend.answer = (args) =>
      makeRowPage({ status: "available", rows: args.query || args.filter !== "all" ? rows.slice(0, 3) : rows });
    draw({ run: liveRun() });
    await screen.findByText("m40");
    const viewport = screen.getByTestId("glw-viewport");
    const topOf = layOut(viewport);
    act(() => scrollTo(viewport, 300));
    const before = topOf("row-20");

    await userEvent.type(screen.getByTestId("glw-search"), "m");
    await waitFor(() => expect(screen.queryByText("m40")).toBeNull());
    await userEvent.clear(screen.getByTestId("glw-search"));
    await screen.findByText("m40");
    await waitFor(() => expect(topOf("row-20")).toBe(before));
    expect(viewport).toHaveAttribute("data-following", "false");

    await userEvent.click(screen.getByRole("button", { name: "Messages" }));
    await waitFor(() => expect(screen.queryByText("m40")).toBeNull());
    await userEvent.click(screen.getByRole("button", { name: "All" }));
    await screen.findByText("m40");
    await waitFor(() => expect(topOf("row-20")).toBe(before));
  });

  it("GLW-FR-UAXV, GLW-FR-KEXN: showing and hiding the protocol events keeps the row of a subagent where it is", async () => {
    const event = (n: number) => makeLogRow(n, `p${n}`, { type: "protocol", kind: "diagnostic" });
    const rows = [
      ...many(1, 9, () => "Check"),
      makeCallRow(10, { tool: "Agent", title: "Look around", childCount: 30 }, { step: "Check" }),
      ...many(100, 120, () => "Check"),
    ];
    const children = many(20, 49, () => "Check");
    const waiting: (() => void)[] = [];
    const answerChildren = async () => {
      await waitFor(() => expect(waiting).not.toHaveLength(0));
      await act(async () => waiting.splice(0).forEach((resolve) => resolve()));
    };
    backend.outline = () => planned();
    backend.answer = async (args) => {
      const shown = args.protocol === true;
      if (args.parent) {
        // The rows of the subagent arrive after the rows around it.
        await new Promise<void>((resolve) => waiting.push(resolve));
        return makeRowPage({ status: "available", rows: shown ? [event(15), event(16), ...children] : children });
      }
      if (args.filter !== "all") return makeRowPage({ status: "available", rows: rows.slice(0, 3) });
      return makeRowPage({ status: "available", rows: shown ? [event(0), ...rows] : rows });
    };
    draw({ run: liveRun() });
    await screen.findByText("m120");
    const viewport = screen.getByTestId("glw-viewport");
    const topOf = layOut(viewport);
    await userEvent.click(screen.getByRole("button", { name: /^Agent, Look around/ }));
    await answerChildren();
    await screen.findByText("m49");
    act(() => scrollTo(viewport, 440));
    const seen = "row-30";
    const before = topOf(seen);
    expect(before).toBeGreaterThanOrEqual(0);
    expect(before).toBeLessThan(100);

    const press = async (name: string) => {
      await userEvent.click(screen.getByRole("button", { name }));
      await waitFor(() => expect(screen.queryByText("m30")).toBeNull());
      await waitFor(() => expect(screen.queryByText("m120")).not.toBeNull());
      // The browser puts the viewport at its start while it holds few rows.
      act(() => {
        viewport.scrollTop = 0;
      });
      await answerChildren();
      await screen.findByText("m30");
      expect(topOf(seen)).toBe(before);
      expect(viewport).toHaveAttribute("data-following", "false");
    };
    await press("Show the protocol events");
    await press("Hide the protocol events");

    await userEvent.click(screen.getByRole("button", { name: "Calls" }));
    await waitFor(() => expect(screen.queryByText("m120")).toBeNull());
    await press("Show the protocol events");
  });
});

describe("the filter", () => {
  it("GLW-FR-DIBR, GLW-FR-SGIN: one filter is active, and it works together with the search over the whole scope", async () => {
    await open();
    const filter = screen.getByRole("group", { name: "Show" });
    const pressed = () =>
      within(filter).getAllByRole("button").filter((b) => b.getAttribute("aria-pressed") === "true").map((b) => b.textContent);
    expect(pressed()).toEqual(["All"]);
    await userEvent.click(within(filter).getByRole("button", { name: "Problems" }));
    expect(pressed()).toEqual(["Problems"]);
    await userEvent.type(screen.getByTestId("glw-search"), "paths");
    await waitFor(() =>
      expect(backend.reads().some((read) => read.filter === "problems" && read.query === "paths")).toBe(true),
    );
  });

  it("GLW-FR-SGIN: a narrowed log opens each group with a match, shows no other, and names the call of a subagent's row", async () => {
    backend.outline = () => planned();
    backend.answer = (args) =>
      makeRowPage({
        status: "available",
        rows:
          args.filter === "problems"
            ? [makeCallRow(2, { outcome: "failed" }, { step: "Inspect", parent: { sequence: 1, label: "Read the module" } })]
            : ROWS,
      });
    draw({ run: liveRun() });
    await screen.findByText("Checking.");
    await userEvent.click(screen.getByRole("button", { name: "Problems" }));
    await waitFor(() => expect(groups().map((g) => g.getAttribute("aria-label"))).toEqual(["Inspect"]));
    expect(screen.getByText("in Read the module")).toBeInTheDocument();
  });

  it("GLW-FR-DIBR, GLW-FR-NYQF: a filter that keeps no row says so, and not that the entry is empty", async () => {
    backend.answer = (args) =>
      makeRowPage({ status: "available", rows: args.filter === "problems" ? [] : ROWS });
    draw({ run: liveRun() });
    await screen.findByText("Checking.");
    await userEvent.click(screen.getByRole("button", { name: "Problems" }));
    expect(await screen.findByTestId("glw-none-filtered")).toBeInTheDocument();
    expect(screen.queryByTestId("glw-empty")).toBeNull();
  });
});

describe("the head of the window", () => {
  it("GLW-FR-OMZA, GLW-FR-CKLZ: it names the agent, the pass and its start, and the pass list says what works", async () => {
    backend.outline = (args) => makeOutline({ live: (args.pass as { pass: number }).pass === 2 });
    draw({
      run: workingRun({
        checkpoint: { ...workingRun().checkpoint, pass: 2, passLimit: 5 },
        liveTurn: { turnKind: "work", steerable: false, backend: { kind: "cli", vendor: "claude_code" } },
      }),
    });
    const facts = await screen.findByTestId("glw-facts");
    expect(facts).toHaveTextContent(/^Claude Code · pass 2 of 5 · started /);
    expect(screen.getByTestId("glw-title").querySelector(".dot--live")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Pass 2, working" })).toBeInTheDocument();
    // An earlier pass names no agent, because the run does not say which it was.
    await userEvent.click(screen.getByRole("button", { name: /^Pass 1/ }));
    expect(screen.getByTestId("glw-facts")).toHaveTextContent(/^pass 1 of 5/);
    await waitFor(() =>
      expect(screen.getByTestId("glw-title").querySelector(".dot--live")).toBeNull(),
    );
  });
});
