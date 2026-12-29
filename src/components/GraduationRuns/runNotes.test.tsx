/**
 * GRU-FR-LKDU / GRU-FR-PKUH / GRU-FR-WKJD / GRU-FR-QOTB / GRU-FR-HFOJ / GRU-FR-JVPU / GRU-FR-VNOS: the
 * agent notes and the follow-ups of a run.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
const logged = vi.fn();
vi.mock("../../logging", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../logging")>();
  return {
    ...actual,
    logInfo: (...args: Parameters<typeof actual.logInfo>) => (logged(...args), actual.logInfo(...args)),
    logWarn: (...args: Parameters<typeof actual.logWarn>) => (logged(...args), actual.logWarn(...args)),
  };
});

import { resetLogBufferForTest } from "../../logging";
import { configureDecompositionRoutes, type DecompositionRoutes } from "../../state/decompositionRoutes";
import { resetToasts, visibleToasts } from "../../state/toasts";
import { factoryState, item, PLAN_DOC } from "../../test/factoryFixtures";
import { makeRun } from "../../test/graduationFixtures";
import type { FactoryState, AgentNote, FollowUp, GraduationRun } from "../../types";
import { notesRefusal, RunNotes } from "./runNotes";

const invoked = vi.mocked(invoke);

const NOW = Date.parse("2026-12-20T10:10:00Z");

const note = (over: Partial<AgentNote> = {}): AgentNote => ({
  id: "n1",
  level: "warning",
  text: "The tests skip the leap-second case.",
  turnKind: "work",
  pass: 2,
  at: "2026-12-20T10:06:00Z",
  state: "new",
  ...over,
});

const followUp = (over: Partial<FollowUp> = {}): FollowUp => ({
  id: "f1",
  kind: "task",
  title: "Move the window to the store",
  description: "Move the velocity window to the SQLite store.",
  reason: "Out of the scope of this task.",
  turnKind: "review",
  pass: 1,
  at: "2026-12-20T09:10:00Z",
  state: "proposed",
  ...over,
});

const runWith = (agentNotes?: AgentNote[], followUps?: FollowUp[]): GraduationRun =>
  makeRun("r1", "working", { agentNotes, followUps } as never);

/** What each command answers, by name. A missing name is refused. */
let answers: Record<string, () => Promise<unknown>>;

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  configureDecompositionRoutes(null);
  logged.mockClear();
  answers = {};
  invoked.mockReset();
  invoked.mockImplementation((command: string) => {
    if (command === "append_log_records") return Promise.resolve();
    const answer = answers[command];
    return answer ? (answer() as Promise<never>) : Promise.reject(new Error(`unexpected command ${command}`));
  });
});
afterEach(cleanup);

function show(run: GraduationRun, extra: { onOpenTask?: (id: string) => void } = {}) {
  const onChanged = vi.fn();
  const view = render(<RunNotes run={run} onChanged={onChanged} nowMs={NOW} {...extra} />);
  return { onChanged, ...view };
}

const callsOf = (command: string) =>
  invoked.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

/** A command whose answer the test releases. */
function held<T>() {
  let release!: (value: T) => void;
  const promise = new Promise<T>((res) => {
    release = res;
  });
  return { promise, release };
}

describe("Agent notes", () => {
  it("GRU-FR-LKDU, GRU-FR-HFOJ: shows nothing while the run has no note and no follow-up", () => {
    const { container, rerender } = show(runWith(undefined, undefined));
    expect(container).toBeEmptyDOMElement();
    rerender(<RunNotes run={runWith([], [])} onChanged={() => {}} nowMs={NOW} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("GRU-FR-LKDU: each row shows the level badge in its tone, the text, the turn, the pass and the age", () => {
    show(
      runWith([
        note(),
        note({ id: "n2", level: "info", turnKind: "merge_review", pass: 1, at: "2026-12-20T08:10:00Z", state: "acknowledged" }),
        note({ id: "n3", level: "info", at: "2026-12-20T10:09:40Z", state: "acknowledged" }),
        note({ id: "n4", level: "info", at: "not a time", state: "acknowledged" }),
      ]),
    );
    const list = screen.getByRole("region", { name: "Agent notes" });
    expect(within(list).getByText("Agent notes")).toBeInTheDocument();
    expect(list).toHaveTextContent("4 notes · 1 new");
    const warning = screen.getByTestId("graduation-agent-note-n1");
    expect(within(warning).getByText("warning")).toHaveClass("badge", "badge--warn");
    expect(within(warning).getByText("The tests skip the leap-second case.")).toBeInTheDocument();
    expect(within(warning).getByText("Work turn · pass 2 · 4 min ago")).toBeInTheDocument();
    const info = screen.getByTestId("graduation-agent-note-n2");
    const badge = within(info).getByText("info");
    expect(badge).toHaveClass("badge");
    expect(badge).not.toHaveClass("badge--warn");
    expect(within(info).getByText("Merge review turn · pass 1 · 2 h ago")).toBeInTheDocument();
    expect(within(screen.getByTestId("graduation-agent-note-n3")).getByText("Work turn · pass 2 · just now")).toBeInTheDocument();
    expect(within(screen.getByTestId("graduation-agent-note-n4")).getByText("Work turn · pass 2")).toBeInTheDocument();
  });

  it("GRU-FR-LKDU: renders the text of a note as text and not as markup", () => {
    show(runWith([note({ text: "<img src=x onerror=alert(1)> **bold**" })]));
    expect(screen.getByText("<img src=x onerror=alert(1)> **bold**")).toBeInTheDocument();
    expect(document.querySelector("img")).toBeNull();
  });

  it("GRU-FR-PKUH: Acknowledge invokes acknowledge_agent_note, and the row then says acknowledged", async () => {
    answers.acknowledge_agent_note = () =>
      Promise.resolve(runWith([note({ state: "acknowledged", acknowledgedAt: "2026-12-20T10:09:00Z" })]));
    const { onChanged } = show(runWith([note()]));
    const row = screen.getByTestId("graduation-agent-note-n1");
    await userEvent.click(within(row).getByRole("button", { name: "Acknowledge" }));
    expect(callsOf("acknowledge_agent_note")).toEqual([{ runId: "r1", noteId: "n1" }]);
    expect(await within(row).findByText("acknowledged")).toBeInTheDocument();
    expect(within(row).queryByRole("button", { name: "Acknowledge" })).toBeNull();
    expect(screen.getByRole("region", { name: "Agent notes" })).toHaveTextContent("1 note");
    expect(screen.getByRole("region", { name: "Agent notes" })).not.toHaveTextContent("new");
    expect(onChanged).toHaveBeenCalledTimes(1);
  });

  it("GRU-FR-PKUH, GRU-FR-JVPU: the busy button keeps the focus, and the row takes it when the button goes away", async () => {
    const call = held<GraduationRun>();
    answers.acknowledge_agent_note = () => call.promise;
    show(runWith([note()]));
    const row = screen.getByTestId("graduation-agent-note-n1");
    const button = within(row).getByRole("button", { name: "Acknowledge" });
    button.focus();
    await userEvent.keyboard("{Enter}");
    expect(button).toHaveFocus();
    call.release(runWith([note({ state: "acknowledged", acknowledgedAt: "2026-12-20T10:09:00Z" })]));
    await within(row).findByText("acknowledged");
    await waitFor(() => expect(row).toHaveFocus());
  });

  it("GRU-FR-PKUH, GRU-FR-WKJD, GRU-FR-QOTB, GRU-FR-ZLVN: the controls stand in order with their names as tooltips, and an acknowledged note shows the muted word in place of its button", () => {
    show(
      runWith([
        note({ state: "acknowledged" }),
        note({ id: "n2", text: "Another." }),
        note({ id: "n3", text: "A third.", state: "acknowledged", draftId: "d-3" }),
      ]),
    );
    const row = screen.getByTestId("graduation-agent-note-n1");
    const tooltips = (id: string) =>
      within(screen.getByTestId(`graduation-agent-note-${id}`))
        .getAllByRole("button")
        .map((button) => [button.getAttribute("aria-label"), button.title]);
    const twice = (...names: string[]) => names.map((name) => [name, name]);
    expect(tooltips("n1")).toEqual(twice("Create follow-up", "Copy note"));
    expect(tooltips("n2")).toEqual(twice("Acknowledge", "Create follow-up", "Copy note"));
    expect(tooltips("n3")).toEqual(twice("Open task", "Copy note"));
    expect(screen.getByText("task created")).toHaveClass("t-meta");
    expect(within(row).getByText("acknowledged")).toHaveClass("t-meta");
    expect(within(row).queryByRole("button", { name: "Acknowledge" })).toBeNull();
    expect(screen.getByText("The tests skip the leap-second case.")).toBeInTheDocument();
  });

  it.each([
    ["Acknowledge", "acknowledge_agent_note", "unknown_note", "The run does not hold this note now.", "agent note acknowledge refused"],
    ["Create follow-up", "create_note_task", "note_has_task", "This note has a task already.", "agent note task refused"],
  ])("GRU-FR-VNOS, GRU-FR-PKUH, GRU-FR-WKJD: a refused %s renders on its row, and the row keeps its state", async (name, command, code, words, record) => {
    answers[command] = () => Promise.reject(code);
    const onOpenTask = vi.fn();
    const { onChanged } = show(runWith([note(), note({ id: "n2" })]), { onOpenTask });
    const row = screen.getByTestId("graduation-agent-note-n1");
    await userEvent.click(within(row).getByRole("button", { name }));
    expect(await within(row).findByRole("alert")).toHaveTextContent(words);
    expect(within(row).getByRole("button", { name: "Acknowledge" })).not.toHaveAttribute("aria-disabled");
    expect(within(row).getByRole("button", { name })).not.toHaveAttribute("aria-disabled");
    expect(onOpenTask).not.toHaveBeenCalled();
    expect(within(screen.getByTestId("graduation-agent-note-n2")).queryByRole("alert")).toBeNull();
    expect(onChanged).not.toHaveBeenCalled();
    // RNF-FR-ZODV: no log record holds the text of a note.
    await waitFor(() =>
      expect(logged).toHaveBeenCalledWith(["frontend"], record, { runId: "r1", noteId: "n1", code }),
    );
    expect(JSON.stringify(logged.mock.calls)).not.toContain("leap-second");
  });
});

describe("Create follow-up", () => {
  it.each(["new", "acknowledged"] as const)(
    "GRU-FR-WKJD, GRU-FR-QOTB, GRU-FR-NXBE: a note that is %s gives a task that opens with no toast, and the row shows it before the run is read again",
    async (state) => {
      answers.create_note_task = () =>
        Promise.resolve(runWith([note({ state: "acknowledged", draftId: "d-9" })]));
      const onOpenTask = vi.fn();
      const { onChanged } = show(runWith([note({ state })]), { onOpenTask });
      const row = screen.getByTestId("graduation-agent-note-n1");
      await userEvent.click(within(row).getByRole("button", { name: "Create follow-up" }));
      expect(await within(row).findByText("task created")).toBeInTheDocument();
      expect(callsOf("create_note_task")).toEqual([{ runId: "r1", noteId: "n1" }]);
      expect(onOpenTask.mock.calls).toEqual([["d-9"]]);
      expect(onChanged).toHaveBeenCalledTimes(1);
      expect(visibleToasts()).toEqual([]);
      expect(within(row).queryByText("acknowledged")).toBeNull();
      expect(within(row).queryByRole("button", { name: "Acknowledge" })).toBeNull();
      expect(within(row).queryByRole("button", { name: "Create follow-up" })).toBeNull();
      const open = within(row).getByRole("button", { name: "Open task" });
      expect(open).toHaveFocus();
      await userEvent.click(open);
      expect(onOpenTask.mock.calls).toEqual([["d-9"], ["d-9"]]);
      expect(callsOf("create_note_task")).toHaveLength(1);
    },
  );

  it("GRU-FR-NXBE: a task that is also a task raises an Info toast that names the feature", async () => {
    answers.create_note_task = () =>
      Promise.resolve(
        runWith([note({ state: "acknowledged", draftId: "d-9", changeRequestFeatureId: "PAY-3" })]),
      );
    const onOpenTask = vi.fn();
    show(runWith([note()]), { onOpenTask });
    await userEvent.click(screen.getByRole("button", { name: "Create follow-up" }));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(onOpenTask.mock.calls).toEqual([["d-9"]]);
    expect(visibleToasts()[0]).toMatchObject({
      level: "Info",
      body: "The task of the note now belongs to the feature PAY-3.",
    });
  });

  it.each([
    ["Acknowledge", "acknowledge_agent_note"],
    ["Create follow-up", "create_note_task"],
  ])("GRU-FR-WKJD: while %s runs, both buttons of the note ignore a click, and another note does not wait", async (name, command) => {
    const call = held<GraduationRun>();
    answers[command] = () => call.promise;
    show(runWith([note(), note({ id: "n2" })]), { onOpenTask: vi.fn() });
    const row = within(screen.getByTestId("graduation-agent-note-n1"));
    await userEvent.click(row.getByRole("button", { name }));
    for (const label of ["Acknowledge", "Create follow-up"]) {
      const button = row.getByRole("button", { name: label });
      expect(button).toHaveAttribute("aria-disabled", "true");
      await userEvent.click(button);
    }
    const ids = () => callsOf(command).map((args) => (args as { noteId: string }).noteId);
    expect([...callsOf("acknowledge_agent_note"), ...callsOf("create_note_task")]).toHaveLength(1);
    const other = within(screen.getByTestId("graduation-agent-note-n2"));
    await userEvent.click(other.getByRole("button", { name }));
    expect(ids()).toEqual(["n1", "n2"]);
    await act(async () => call.release(runWith([note({ state: "acknowledged" }), note({ id: "n2" })])));
  });
});

describe("Copy note", () => {
  const original = Object.getOwnPropertyDescriptor(navigator, "clipboard");
  const setClipboard = (value: unknown) =>
    Object.defineProperty(navigator, "clipboard", { value, configurable: true });
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
    if (original) Object.defineProperty(navigator, "clipboard", original);
    else Reflect.deleteProperty(navigator, "clipboard");
  });

  const rowOf = (id: string) => screen.getByTestId(`graduation-agent-note-${id}`);
  /** Clicks the copy control of a row, and lets its write end. */
  const copy = (id: string) =>
    act(async () => {
      fireEvent.click(within(rowOf(id)).getByRole("button", { name: "Copy note" }));
    });
  /** The copy icon is a sheet with a `rect`; the check mark has none. */
  const showsCopyIcon = (id: string) =>
    within(rowOf(id)).getByRole("button", { name: "Copy note" }).querySelector("svg rect") !== null;
  const advance = (ms: number) => act(async () => void vi.advanceTimersByTime(ms));

  it.each(["new", "acknowledged"] as const)(
    "GRU-FR-HZES, GRU-FR-ZLVN: on a note in the state %s, the control copies the exact text, and shows the check mark and says Copied for 2 seconds after the last copy",
    async (state) => {
      const writeText = vi.fn((_text: string) => Promise.resolve());
      setClipboard({ writeText });
      const text = "  First line.\n\n<b>`code`</b> \n";
      show(runWith([note({ text, state }), note({ id: "n2" })]));
      const status = within(rowOf("n1")).getByRole("status");
      expect(status).toBeEmptyDOMElement();
      expect(showsCopyIcon("n1")).toBe(true);
      await copy("n1");
      expect(writeText.mock.calls).toEqual([[text]]);
      expect(status).toHaveTextContent("Copied");
      expect(within(rowOf("n2")).getByRole("status")).toBeEmptyDOMElement();
      await advance(1999);
      await copy("n1");
      await advance(1999);
      expect(status).toHaveTextContent("Copied");
      expect(showsCopyIcon("n1")).toBe(false);
      // The check mark of a copy is not the icon of Acknowledge.
      const drawing = (id: string, name: string) =>
        within(rowOf(id)).getByRole("button", { name }).querySelector("svg")?.innerHTML;
      expect(drawing("n1", "Copy note")).not.toBe(drawing("n2", "Acknowledge"));
      await advance(1);
      expect(status).toBeEmptyDOMElement();
      expect(showsCopyIcon("n1")).toBe(true);
      // RNF-FR-ZODV: one record for each write, and no text of the note.
      const record = [["frontend"], "agent note copied", { runId: "r1", noteId: "n1" }];
      expect(logged.mock.calls).toEqual([record, record]);
    },
  );

  it.each([
    ["is refused", { writeText: () => Promise.reject(new DOMException("leap-second", "NotAllowedError")) }, "NotAllowedError"],
    ["has no clipboard", undefined, "unavailable"],
  ])("GRU-FR-HZES: a write that %s renders on its row until a later copy succeeds", async (_name, clipboard, reason) => {
    setClipboard(clipboard);
    show(runWith([note(), note({ id: "n2" })]));
    await copy("n1");
    expect(within(rowOf("n1")).getByRole("alert")).toHaveTextContent("The note could not be copied.");
    expect(within(rowOf("n1")).getByRole("status")).toBeEmptyDOMElement();
    expect(within(rowOf("n2")).queryByRole("alert")).toBeNull();
    // RNF-FR-ZODV: the name of the error alone, and not its message.
    expect(logged.mock.calls).toEqual([
      [["frontend"], "agent note could not be copied", { runId: "r1", noteId: "n1", reason }],
    ]);
    await advance(2000);
    await copy("n1");
    expect(within(rowOf("n1")).getByRole("alert")).toBeInTheDocument();
    setClipboard({ writeText: () => Promise.resolve() });
    await copy("n1");
    expect(within(rowOf("n1")).queryByRole("alert")).toBeNull();
    // A failure while the check mark shows takes the check mark away.
    setClipboard(clipboard);
    await copy("n1");
    expect(within(rowOf("n1")).getByRole("alert")).toBeInTheDocument();
    expect(showsCopyIcon("n1")).toBe(true);
  });
});

describe("Follow-ups", () => {
  beforeEach(() => {
    // The run belongs to no Factory item.
    answers.get_factory_state = () => Promise.resolve(factoryState({ items: [] }));
  });

  it("GRU-FR-JVPU: before the plan is read, no act shows that can put the work in the wrong place", async () => {
    const state = held<FactoryState>();
    answers.get_factory_state = () => state.promise;
    show(runWith(undefined, [followUp()]));
    expect(screen.getByRole("button", { name: "Dismiss" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Create task" })).toBeNull();
    state.release(factoryState({ items: [] }));
    expect(await screen.findByRole("button", { name: "Create task" })).toBeInTheDocument();
  });

  it("GRU-FR-HFOJ: the Follow-ups list stands below the Agent notes", () => {
    show(runWith([note()], [followUp()]));
    const notes = screen.getByTestId("graduation-agent-notes");
    const followUps = screen.getByTestId("graduation-follow-ups");
    expect(notes.compareDocumentPosition(followUps) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(within(followUps).getByText("Follow-ups")).toBeInTheDocument();
  });

  it("GRU-FR-HFOJ: a row shows the kind badge, the title, the reason, the turn, the pass and the age, and the description closed by default", async () => {
    show(runWith(undefined, [followUp(), followUp({ id: "f2", kind: "defect", state: "dismissed", description: "" })]));
    const row = screen.getByTestId("graduation-follow-up-f1");
    expect(within(row).getByText("task")).toHaveClass("badge");
    const other = screen.getByTestId("graduation-follow-up-f2");
    expect(within(other).getByText("defect")).toHaveClass("badge");
    expect(within(other).queryByRole("button", { name: "Description" })).toBeNull();
    expect(within(row).getByText("Move the window to the store")).toBeInTheDocument();
    expect(within(row).getByText("Out of the scope of this task.")).toBeInTheDocument();
    expect(within(row).getByText("Review turn · pass 1 · 1 h ago")).toBeInTheDocument();
    const toggle = within(row).getByRole("button", { name: "Description" });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(within(row).queryByText("Move the velocity window to the SQLite store.")).toBeNull();
    await userEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    expect(within(row).getByText("Move the velocity window to the SQLite store.")).toBeInTheDocument();
    await userEvent.click(toggle);
    expect(within(row).queryByText("Move the velocity window to the SQLite store.")).toBeNull();
  });

  it("GRU-FR-HFOJ: renders the title, the reason and the description as text and not as markup", async () => {
    show(
      runWith(undefined, [
        followUp({ title: "<b>title</b>", reason: "<i>reason</i>", description: "<script>x()</script>" }),
      ]),
    );
    expect(screen.getByText("<b>title</b>")).toBeInTheDocument();
    expect(screen.getByText("<i>reason</i>")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Description" }));
    expect(screen.getByText("<script>x()</script>")).toBeInTheDocument();
    expect(document.querySelector("b, i, script")).toBeNull();
  });

  it("GRU-FR-JVPU: a proposed follow-up shows Create task and Dismiss, and Dismiss invokes decide_follow_up with dismiss", async () => {
    answers.decide_follow_up = () => Promise.resolve(runWith(undefined, [followUp({ state: "dismissed" })]));
    const { onChanged } = show(runWith(undefined, [followUp()]));
    const row = screen.getByTestId("graduation-follow-up-f1");
    expect(await within(row).findByRole("button", { name: "Create task" })).toBeInTheDocument();
    await userEvent.click(within(row).getByRole("button", { name: "Dismiss" }));
    expect(callsOf("decide_follow_up")).toEqual([{ runId: "r1", followUpId: "f1", decision: "dismiss", revision: 0 }]);
    expect(await within(row).findByText("dismissed")).toHaveClass("t-meta");
    expect(within(row).queryByRole("button", { name: "Create task" })).toBeNull();
    expect(within(row).queryByRole("button", { name: "Dismiss" })).toBeNull();
    expect(onChanged).toHaveBeenCalledTimes(1);
    expect(visibleToasts()).toHaveLength(0);
  });

  it.each([
    ["running", "Starts after Card form merges."],
    ["merged", "Starts at once."],
  ] as const)("GRU-FR-JVPU, RNF-FR-MBVE: in a run of a feature whose task is %s, one act puts the follow-up in the plan and starts it", async (status, words) => {
    answers.get_factory_state = () => Promise.resolve(factoryState({ items: [item("t2", "task", { runs: ["r1"], status })] }));
    answers.get_delivery_source = () => Promise.resolve({ kind: "file", flowId: "flows/plan.flow" });
    answers.load_artifact_contents_by_id = () => Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
    answers.decide_follow_up = () => Promise.resolve(runWith(undefined, [followUp({ state: "accepted", draftId: "d-9" })]));
    show(runWith(undefined, [followUp()]));
    const row = screen.getByTestId("graduation-follow-up-f1");
    expect(await within(row).findByText(words)).toBeInTheDocument();
    expect(within(row).getByRole("button", { name: "Add to the plan only" })).toBeInTheDocument();
    await userEvent.click(within(row).getByRole("button", { name: "Go" }));
    expect(callsOf("decide_follow_up")).toEqual([{ runId: "r1", followUpId: "f1", decision: "go", revision: 0 }]);
  });

  it("GRU-FR-JVPU: the buttons of a row are disabled while its decision is in flight, and another row stays enabled", async () => {
    const call = held<GraduationRun>();
    answers.decide_follow_up = () => call.promise;
    show(runWith(undefined, [followUp(), followUp({ id: "f2" })]));
    const row = screen.getByTestId("graduation-follow-up-f1");
    await userEvent.click(await within(row).findByRole("button", { name: "Create task" }));
    expect(within(row).getByRole("button", { name: "Create task" })).toHaveAttribute("aria-disabled", "true");
    expect(within(row).getByRole("button", { name: "Dismiss" })).toHaveAttribute("aria-disabled", "true");
    expect(within(screen.getByTestId("graduation-follow-up-f2")).getByRole("button", { name: "Create task" })).not.toHaveAttribute("aria-disabled");
    call.release(runWith(undefined, [followUp({ state: "accepted", draftId: "d-9" }), followUp({ id: "f2" })]));
    expect(await within(row).findByText("task created")).toBeInTheDocument();
  });

  it("GRU-FR-JVPU, GRU-FR-VNOS: Create task accepts, the row says task created, and an Info toast names the task", async () => {
    answers.decide_follow_up = () =>
      Promise.resolve(runWith(undefined, [followUp({ state: "accepted", draftId: "d-9" })]));
    const onOpenTask = vi.fn();
    show(runWith(undefined, [followUp()]), { onOpenTask });
    const row = screen.getByTestId("graduation-follow-up-f1");
    await userEvent.click(await within(row).findByRole("button", { name: "Create task" }));
    expect(callsOf("decide_follow_up")).toEqual([{ runId: "r1", followUpId: "f1", decision: "accept", revision: 0 }]);
    expect(await within(row).findByText("task created")).toBeInTheDocument();
    const toasts = visibleToasts();
    expect(toasts).toHaveLength(1);
    expect(toasts[0]).toMatchObject({
      level: "Info",
      title: "Task created",
      body: 'The task "Move the window to the store" is created.',
      address: null,
    });
    toasts[0].link?.onActivate();
    expect(onOpenTask).toHaveBeenCalledWith("d-9");
  });

  it("GRU-FR-VNOS: the toast of a run of a Factory item says the task is also a task of the feature", async () => {
    answers.decide_follow_up = () =>
      Promise.resolve(
        runWith(undefined, [followUp({ state: "accepted", draftId: "d-9", changeRequestFeatureId: "f3" })]),
      );
    show(runWith(undefined, [followUp()]));
    await userEvent.click(await screen.findByRole("button", { name: "Create task" }));
    await screen.findByText("task created");
    expect(visibleToasts()[0]).toMatchObject({
      level: "Info",
      body: 'The task "Move the window to the store" is created in the feature f3.',
    });
  });

  it("GRU-FR-JVPU: the answer shows at once, also while a read of the run still holds the proposed follow-up", async () => {
    answers.decide_follow_up = () =>
      Promise.resolve(runWith(undefined, [followUp({ state: "accepted", draftId: "d-9" })]));
    const { rerender } = show(runWith(undefined, [followUp()]));
    await userEvent.click(await screen.findByRole("button", { name: "Create task" }));
    await screen.findByText("task created");
    rerender(<RunNotes run={runWith(undefined, [followUp()])} onChanged={() => {}} nowMs={NOW} />);
    expect(screen.getByText("task created")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Create task" })).toBeNull();
  });

  it("GRU-FR-JVPU: an accepted follow-up shows task created and Open task, which opens its task", async () => {
    const onOpenTask = vi.fn();
    show(runWith(undefined, [followUp({ state: "accepted", draftId: "d-7" }), followUp({ id: "f2", state: "accepted" })]), {
      onOpenTask,
    });
    const row = screen.getByTestId("graduation-follow-up-f1");
    expect(within(row).getByText("task created")).toHaveClass("t-meta");
    expect(within(row).queryByRole("button", { name: "Create task" })).toBeNull();
    await userEvent.click(within(row).getByRole("button", { name: "Open task" }));
    expect(onOpenTask).toHaveBeenCalledWith("d-7");
    // A record with no task id offers nothing to open.
    expect(within(screen.getByTestId("graduation-follow-up-f2")).queryByRole("button", { name: "Open task" })).toBeNull();
  });

  it("GRU-FR-JVPU: where the host gives no task route, Open task opens the task through the shell", async () => {
    const openTask = vi.fn();
    configureDecompositionRoutes({ openTask } as unknown as DecompositionRoutes);
    show(runWith(undefined, [followUp({ state: "accepted", draftId: "d-7" })]));
    await userEvent.click(screen.getByRole("button", { name: "Open task" }));
    expect(openTask).toHaveBeenCalledWith("d-7");
  });

  it("GRU-FR-VNOS: a refused decision renders on its row, the row keeps its state, and no toast shows", async () => {
    answers.decide_follow_up = () => Promise.reject(new Error("follow_up_decided"));
    const { onChanged } = show(runWith(undefined, [followUp(), followUp({ id: "f2" })]));
    const row = screen.getByTestId("graduation-follow-up-f1");
    await userEvent.click(await within(row).findByRole("button", { name: "Create task" }));
    expect(await within(row).findByRole("alert")).toHaveTextContent("This follow-up has a decision already.");
    expect(within(row).getByRole("button", { name: "Create task" })).not.toHaveAttribute("aria-disabled");
    expect(within(row).getByRole("button", { name: "Dismiss" })).not.toHaveAttribute("aria-disabled");
    expect(within(screen.getByTestId("graduation-follow-up-f2")).queryByRole("alert")).toBeNull();
    expect(onChanged).not.toHaveBeenCalled();
    expect(visibleToasts()).toHaveLength(0);
    // RNF-FR-ZODV: no log record holds a title, a reason, or a description.
    await waitFor(() =>
      expect(logged).toHaveBeenCalledWith(["frontend"], "follow-up decision refused", {
        runId: "r1",
        followUpId: "f1",
        decision: "accept",
        code: "follow_up_decided",
      }),
    );
    expect(JSON.stringify(logged.mock.calls)).not.toMatch(/Move the window|scope of this task|SQLite/);
  });

  it("GRU-FR-VNOS: a second try clears the refusal of the first", async () => {
    let refuse = true;
    answers.decide_follow_up = () =>
      refuse
        ? Promise.reject("run_not_found")
        : Promise.resolve(runWith(undefined, [followUp({ state: "dismissed" })]));
    show(runWith(undefined, [followUp()]));
    const row = screen.getByTestId("graduation-follow-up-f1");
    await userEvent.click(within(row).getByRole("button", { name: "Dismiss" }));
    expect(await within(row).findByRole("alert")).toHaveTextContent("The run was not found.");
    refuse = false;
    await userEvent.click(within(row).getByRole("button", { name: "Dismiss" }));
    expect(await within(row).findByText("dismissed")).toBeInTheDocument();
    expect(within(row).queryByRole("alert")).toBeNull();
  });
});

describe("the refusal words", () => {
  it("GRU-FR-VNOS: each refusal code of the commands reads in words, and a task storage error keeps its text", () => {
    expect(notesRefusal("unknown_note")).toBe("The run does not hold this note now.");
    expect(notesRefusal("note_has_task")).toBe("This note has a task already.");
    expect(notesRefusal("unknown_follow_up")).toBe("The run does not hold this follow-up now.");
    expect(notesRefusal("Error: follow_up_decided")).toBe("This follow-up has a decision already.");
    expect(notesRefusal(new Error("run_not_found"))).toBe("The run was not found.");
    expect(notesRefusal("task_name_taken: Move the window")).toBe("task_name_taken: Move the window");
  });
});
