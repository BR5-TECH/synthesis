/**
 * The steer composer, the pending rows, and the Author steering section
 * (`../../../specifications/ui/RSG-run-steering.md` RSG-FR-CHUQ, RSG-FR-ZRVF,
 * RSG-FR-SMOD, RSG-FR-PLXY, RSG-FR-XAEI, RSG-FR-FWUN, RSG-FR-ERBM,
 * RSG-FR-OMHT, RSG-FR-MOJT; `GRU-graduation-runs.md` GRU-FR-UEYS, GRU-FR-XGJH).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { makeActivityEntry, makeLogPage, makeLogs, makeQueue, makeRun } from "../../test/graduationFixtures";
import type { GraduationRun, LiveTurn, PendingPermission, ProjectAgent, SteeringEntry } from "../../types";
import { publishProjectAgents, resetAgentRegistry } from "../../state/agentRegistry";
import { resetAppPreferencesCache } from "../../state/appPreferences";
import { forgetEveryDraft } from "../../state/escalationDrafts";
import { forgetEverything } from "../../state/graduationSelection";
import { resetLogBufferForTest } from "../../logging";
import { COALESCE_MS } from "../../state/graduation";
import { GRADUATION_STEERING_CHANGED } from "../../steeringEvents";
import { GraduationRuns } from ".";
import { RunSteering } from "./runSteering";
import { STEER_PLACEHOLDER, STEERING_NEEDS_PROTOCOL } from "./steerComposer";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

const invoked = vi.mocked(invoke);
const listened = vi.mocked(listen);

/** How the next send and the next withdrawal settle, where a test sets it. */
let steer: () => Promise<unknown>;
let withdraw: () => Promise<unknown>;
let queue = makeQueue([]);

const entry = (over: Partial<SteeringEntry> & { id: string }): SteeringEntry => ({
  text: "Also cover the empty case",
  mode: "after_step",
  state: "queued",
  turnKind: "work",
  pass: 1,
  submittedAt: "2026-12-18T10:00:00Z",
  deliveredAt: null,
  ...over,
});

beforeEach(() => {
  resetAgentRegistry();
  resetLogBufferForTest();
  resetAppPreferencesCache();
  forgetEverything();
  forgetEveryDraft();
  queue = makeQueue([]);
  steer = () => Promise.resolve(entry({ id: "st-new", mode: "interrupt" }));
  withdraw = () => Promise.resolve(entry({ id: "st-1", state: "withdrawn" }));
  invoked.mockReset();
  invoked.mockImplementation((command: string, args?: unknown) => {
    switch (command) {
      case "append_log_records":
        return Promise.resolve(undefined);
      case "steer_graduation_turn":
        return steer();
      case "withdraw_graduation_steering":
        return withdraw();
      case "list_graduation_queue":
        return Promise.resolve(queue);
      case "load_app_preferences":
        return Promise.resolve({ graduationRailWidthFraction: 0.2 });
      case "list_work_streams":
        return Promise.resolve([]);
      case "read_graduation_logs": {
        const kinds = (args as { kinds?: string[] }).kinds ?? [];
        if (kinds[0] === "message") {
          const line = makeActivityEntry(7, "", { kind: "message", run_id: "r1" });
          (line.record as Record<string, unknown>).summary = "Editing the parser";
          return Promise.resolve(makeLogPage({ status: "available", entries: [line] }));
        }
        return Promise.resolve(makeLogPage({ status: "empty", entries: [] }));
      }
      default:
        return Promise.reject(new Error(`unexpected command ${command}`));
    }
  });
  listened.mockReset();
  listened.mockImplementation(async () => () => {});
});

afterEach(() => {
  vi.useRealTimers();
  cleanup();
  vi.restoreAllMocks();
});

const acpTurn: LiveTurn = {
  turnKind: "work",
  backend: {
    kind: "protocol",
    backendId: "pab-1",
    name: "Gemini coder",
    protocol: "acp",
    transport: "acp_websocket",
  },
  steerable: true,
};

const cliTurn: LiveTurn = {
  turnKind: "work",
  backend: { kind: "cli", vendor: "claude_code" },
  steerable: false,
};

const permission: PendingPermission = {
  id: "p1",
  title: 'Run "pnpm test"',
  kind: "execute",
  paths: [],
  command: "pnpm test",
  options: [{ optionId: "once", name: "Allow once", kind: "allow_once" }],
  requestedAt: "2026-12-18T10:00:00Z",
};

const live = (over: Partial<GraduationRun> = {}): GraduationRun =>
  makeRun("r1", "working", { liveTurn: acpTurn, ...over });

const field = () => screen.getByRole("textbox", { name: "Message to the agent" });
const sendNow = () => screen.getByRole("button", { name: /^Send now/ });
const sendLater = () => screen.getByRole("button", { name: "Send after current step" });
const steerCalls = () => invoked.mock.calls.filter(([command]) => command === "steer_graduation_turn");

describe("the steer composer (RSG-FR-CHUQ)", () => {
  it("RSG-FR-CHUQ: a steerable turn shows the field, Send after current step, and the primary Send now", () => {
    render(<RunSteering run={live()} onAnswered={() => {}} />);
    expect(field()).toHaveAttribute("placeholder", STEER_PLACEHOLDER);
    expect(field().tagName).toBe("TEXTAREA");
    expect(sendNow()).toHaveClass("btn--primary");
    expect(sendLater()).not.toHaveClass("btn--primary");
  });

  it("RSG-FR-CHUQ, RSG-FR-YKGB: the permission cards stand above the composer", () => {
    render(<RunSteering run={live({ pendingPermissions: [permission] })} onAnswered={() => {}} />);
    const card = screen.getByTestId("graduation-permission");
    const composer = screen.getByTestId("graduation-steer-composer");
    expect(card.compareDocumentPosition(composer) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("RSG-FR-CHUQ: a run with no live turn shows no composer", () => {
    render(
      <RunSteering
        run={makeRun("r1", "interrupted", { steering: [entry({ id: "st-1", state: "undelivered" })] })}
        onAnswered={() => {}}
      />,
    );
    expect(screen.queryByTestId("graduation-steer-composer")).toBeNull();
    expect(screen.getByTestId("graduation-author-steering")).toBeInTheDocument();
  });
});

describe("the send modes and the keyboard (RSG-FR-ZRVF)", () => {
  it("RSG-FR-ZRVF: Send now sends the mode interrupt, and Send after current step the mode after_step", async () => {
    const user = userEvent.setup();
    render(<RunSteering run={live()} onAnswered={() => {}} />);
    await user.type(field(), "Use the new parser");
    await user.click(sendNow());
    await waitFor(() => expect(field()).toHaveValue(""));
    await user.type(field(), "Then add a test");
    await user.click(sendLater());
    await waitFor(() => expect(steerCalls()).toHaveLength(2));
    expect(steerCalls()[0][1]).toEqual({ runId: "r1", text: "Use the new parser", mode: "interrupt" });
    expect(steerCalls()[1][1]).toEqual({ runId: "r1", text: "Then add a test", mode: "after_step" });
  });

  it("RSG-FR-ZRVF: Ctrl+Enter is Send now and Shift+Ctrl+Enter is Send after current step", async () => {
    render(<RunSteering run={live()} onAnswered={() => {}} />);
    fireEvent.change(field(), { target: { value: "Stop editing the lexer" } });
    fireEvent.keyDown(field(), { key: "Enter", ctrlKey: true });
    await waitFor(() => expect(field()).toHaveValue(""));
    fireEvent.change(field(), { target: { value: "Run the checks again" } });
    fireEvent.keyDown(field(), { key: "Enter", ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(steerCalls()).toHaveLength(2));
    expect(steerCalls().map(([, args]) => (args as { mode: string }).mode)).toEqual([
      "interrupt",
      "after_step",
    ]);
  });

  it("RSG-FR-ZRVF: on macOS Cmd+Enter is Send now, and Enter alone sends nothing", async () => {
    vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    render(<RunSteering run={live()} onAnswered={() => {}} />);
    fireEvent.change(field(), { target: { value: "Keep the old API" } });
    fireEvent.keyDown(field(), { key: "Enter" });
    fireEvent.keyDown(field(), { key: "Enter", ctrlKey: true });
    expect(steerCalls()).toHaveLength(0);
    fireEvent.keyDown(field(), { key: "Enter", metaKey: true, shiftKey: true });
    await waitFor(() => expect(steerCalls()).toHaveLength(1));
    expect((steerCalls()[0][1] as { mode: string }).mode).toBe("after_step");
  });
});

describe("the enablement, the counter, and a successful send (RSG-FR-SMOD)", () => {
  it("RSG-FR-SMOD: both buttons are disabled for an empty or blank text, and the shortcut sends nothing", () => {
    render(<RunSteering run={live()} onAnswered={() => {}} />);
    expect(sendNow()).toBeDisabled();
    expect(sendLater()).toBeDisabled();
    fireEvent.change(field(), { target: { value: "   \n  " } });
    expect(sendNow()).toBeDisabled();
    expect(sendLater()).toBeDisabled();
    fireEvent.keyDown(field(), { key: "Enter", ctrlKey: true });
    expect(steerCalls()).toHaveLength(0);
  });

  it("RSG-FR-SMOD: the counter shows past 7000 characters, and the buttons are disabled past 8000", () => {
    render(<RunSteering run={live()} onAnswered={() => {}} />);
    fireEvent.change(field(), { target: { value: "a".repeat(7000) } });
    expect(screen.queryByTestId("graduation-steer-counter")).toBeNull();
    fireEvent.change(field(), { target: { value: "a".repeat(7001) } });
    expect(screen.getByTestId("graduation-steer-counter")).toHaveTextContent("7001 / 8000");
    fireEvent.change(field(), { target: { value: `  ${"a".repeat(8000)}  ` } });
    expect(sendNow()).toBeEnabled();
    expect(sendLater()).toBeEnabled();
    fireEvent.change(field(), { target: { value: "a".repeat(8001) } });
    expect(screen.getByTestId("graduation-steer-counter")).toHaveTextContent("8001 / 8000");
    expect(sendNow()).toBeDisabled();
    expect(sendLater()).toBeDisabled();
  });

  it("RSG-FR-SMOD: the buttons are disabled while a send is outstanding, and a success clears the field", async () => {
    let settle: (value: SteeringEntry) => void = () => {};
    steer = () => new Promise((resolve) => (settle = resolve));
    const onAnswered = vi.fn();
    render(<RunSteering run={live()} onAnswered={onAnswered} />);
    fireEvent.change(field(), { target: { value: "Prefer the iterative form" } });
    fireEvent.click(sendNow());
    expect(sendNow()).toBeDisabled();
    expect(sendLater()).toBeDisabled();
    fireEvent.keyDown(field(), { key: "Enter", ctrlKey: true });
    expect(steerCalls()).toHaveLength(1);
    await act(async () => settle(entry({ id: "st-9", mode: "interrupt" })));
    await waitFor(() => expect(field()).toHaveValue(""));
    expect(onAnswered).toHaveBeenCalledTimes(1);
  });
});

describe("a refused send (RSG-FR-PLXY)", () => {
  it.each([
    ["no_live_turn", "The turn ended before the message could be sent."],
    ["steering_unsupported", "This turn cannot take messages."],
    ["text_too_long", "The message is longer than 8000 characters."],
    ["text_empty", "Write a message before you send it."],
    ["run_not_found", "This run no longer exists."],
  ])("RSG-FR-PLXY: the refusal %s keeps the text and reads in words under the field", async (code, words) => {
    steer = () => Promise.reject(code);
    render(<RunSteering run={live()} onAnswered={() => {}} />);
    fireEvent.change(field(), { target: { value: "Rename the module" } });
    fireEvent.click(sendNow());
    const refusal = await screen.findByTestId("graduation-steer-refusal");
    expect(refusal).toHaveTextContent(words);
    expect(refusal).toHaveAttribute("role", "alert");
    expect(field()).toHaveValue("Rename the module");
    expect(field().compareDocumentPosition(refusal) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(sendNow()).toBeEnabled();
  });

  it("RSG-FR-PLXY: the next send clears the earlier refusal", async () => {
    steer = () => Promise.reject("no_live_turn");
    render(<RunSteering run={live()} onAnswered={() => {}} />);
    fireEvent.change(field(), { target: { value: "Rename the module" } });
    fireEvent.click(sendNow());
    await screen.findByTestId("graduation-steer-refusal");
    steer = () => Promise.resolve(entry({ id: "st-2" }));
    fireEvent.click(sendLater());
    await waitFor(() => expect(screen.queryByTestId("graduation-steer-refusal")).toBeNull());
    await waitFor(() => expect(field()).toHaveValue(""));
  });
});

describe("a live CLI turn (RSG-FR-XAEI)", () => {
  it("RSG-FR-XAEI: a CLI turn shows one muted line and no field and no send button", () => {
    render(<RunSteering run={live({ liveTurn: cliTurn })} onAnswered={() => {}} />);
    expect(screen.getByTestId("graduation-steering-cli")).toHaveTextContent(STEERING_NEEDS_PROTOCOL);
    expect(screen.getByTestId("graduation-steering-cli")).toHaveClass("t-meta");
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.queryByRole("button", { name: /Send/ })).toBeNull();
  });

  it("RSG-FR-XAEI: a steerable turn shows no such line", () => {
    render(<RunSteering run={live()} onAnswered={() => {}} />);
    expect(screen.queryByTestId("graduation-steering-cli")).toBeNull();
  });
});

describe("a CLI turn whose agent reads the messages (RSG-FR-MOJT)", () => {
  const onRead: LiveTurn = { ...cliTurn, steerable: true, delivery: "on_read" };

  it("RSG-FR-MOJT, RSG-FR-XAEI: the composer shows one Send button, the hint, and no muted CLI line", () => {
    render(<RunSteering run={live({ liveTurn: onRead })} onAnswered={() => {}} />);
    expect(screen.getByRole("textbox", { name: "Message to the agent" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Send/ })).toHaveClass("btn--primary");
    expect(screen.queryByRole("button", { name: /Send now/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /Send after current step/ })).toBeNull();
    expect(screen.getByTestId("graduation-steer-on-read")).toHaveTextContent(
      "The agent reads the message at its next tool call.",
    );
    expect(screen.queryByTestId("graduation-steering-cli")).toBeNull();
  });

  it("RSG-FR-MOJT: Send and Ctrl+Enter send the mode after_step", async () => {
    render(<RunSteering run={live({ liveTurn: onRead })} onAnswered={() => {}} />);
    const field = screen.getByRole("textbox", { name: "Message to the agent" });
    await userEvent.type(field, "Use the new parser");
    fireEvent.click(screen.getByRole("button", { name: /^Send/ }));
    await waitFor(() => expect(steerCalls()).toHaveLength(1));
    expect(steerCalls()[0][1]).toMatchObject({ mode: "after_step" });
    await waitFor(() => expect(field).toHaveValue(""));
    await userEvent.type(field, "Then the docs");
    await waitFor(() => expect(screen.getByRole("button", { name: /^Send/ })).toBeEnabled());
    fireEvent.keyDown(field, { key: "Enter", ctrlKey: true, metaKey: true });
    await waitFor(() => expect(steerCalls()).toHaveLength(2));
    expect(steerCalls()[1][1]).toMatchObject({ mode: "after_step" });
  });

  it.each([
    ["with no delivery", acpTurn],
    ["with the delivery prompt", { ...acpTurn, delivery: "prompt" } as LiveTurn],
  ])("RSG-FR-CHUQ, RSG-FR-MOJT: a protocol turn %s keeps the two buttons", (_, liveTurn) => {
    render(<RunSteering run={live({ liveTurn })} onAnswered={() => {}} />);
    expect(screen.getByRole("button", { name: /Send now/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Send after current step/ })).toBeInTheDocument();
    expect(screen.queryByTestId("graduation-steer-on-read")).toBeNull();
  });

  it("RSG-FR-MOJT: the hint is under the field, and Send names its keys", () => {
    render(<RunSteering run={live({ liveTurn: onRead })} onAnswered={() => {}} />);
    const hint = screen.getByTestId("graduation-steer-on-read");
    expect(field().compareDocumentPosition(hint) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Send/ })).toHaveAttribute("aria-keyshortcuts");
  });

  it("RSG-FR-MOJT, RSG-FR-SMOD: Send is disabled with no text, past 8000 characters, and while a send is outstanding", async () => {
    let settle: (value: SteeringEntry) => void = () => {};
    steer = () => new Promise((resolve) => (settle = resolve));
    render(<RunSteering run={live({ liveTurn: onRead })} onAnswered={() => {}} />);
    const send = () => screen.getByRole("button", { name: /^Send/ });
    expect(send()).toBeDisabled();
    fireEvent.change(field(), { target: { value: "a".repeat(8001) } });
    expect(send()).toBeDisabled();
    fireEvent.change(field(), { target: { value: "Use the new parser" } });
    expect(send()).toBeEnabled();
    fireEvent.click(send());
    expect(send()).toBeDisabled();
    await act(async () => settle(entry({ id: "st-9" })));
    await waitFor(() => expect(field()).toHaveValue(""));
  });

  it("RSG-FR-MOJT, RSG-FR-PLXY: a refusal keeps the text and the one Send button", async () => {
    steer = () => Promise.reject("no_live_turn");
    render(<RunSteering run={live({ liveTurn: onRead })} onAnswered={() => {}} />);
    fireEvent.change(field(), { target: { value: "Rename the module" } });
    fireEvent.click(screen.getByRole("button", { name: /^Send/ }));
    expect(await screen.findByTestId("graduation-steer-refusal")).toBeInTheDocument();
    expect(field()).toHaveValue("Rename the module");
    expect(screen.getByRole("button", { name: /^Send/ })).toBeEnabled();
    expect(screen.queryByRole("button", { name: /Send now/ })).toBeNull();
  });

  it("RSG-FR-MOJT, RSG-FR-XAEI: a CLI turn whose tools attach swaps the muted line for the composer", () => {
    const { rerender } = render(<RunSteering run={live({ liveTurn: cliTurn })} onAnswered={() => {}} />);
    expect(screen.getByTestId("graduation-steering-cli")).toBeInTheDocument();
    rerender(<RunSteering run={live({ liveTurn: onRead })} onAnswered={() => {}} />);
    expect(screen.queryByTestId("graduation-steering-cli")).toBeNull();
    expect(screen.getByTestId("graduation-steer-on-read")).toBeInTheDocument();
  });

  it("RSG-FR-MOJT: after a send, focus goes back to the field, not to the body", async () => {
    render(<RunSteering run={live({ liveTurn: onRead })} onAnswered={() => {}} />);
    await userEvent.type(field(), "Use the new parser");
    await userEvent.click(screen.getByRole("button", { name: /^Send/ }));
    await waitFor(() => expect(field()).toHaveValue(""));
    await waitFor(() => expect(field()).toHaveFocus());
  });
});

describe("the pending rows (RSG-FR-FWUN)", () => {
  const log = [
    entry({ id: "st-1", mode: "after_step", text: "Also cover the empty case\nand the full one" }),
    entry({ id: "st-2", mode: "interrupt", state: "delivered", text: "Use the new parser" }),
    entry({ id: "st-3", mode: "interrupt", text: "Stop and rename" }),
    entry({ id: "st-4", state: "withdrawn", text: "Never mind" }),
  ];

  it("RSG-FR-FWUN: each queued entry is a row under the composer with its mode in words and its first line", () => {
    render(<RunSteering run={live({ steering: log })} onAnswered={() => {}} />);
    const rows = screen.getAllByTestId("graduation-steering-pending");
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent("Queued after current step");
    expect(rows[0]).toHaveTextContent("“Also cover the empty case”");
    expect(rows[0]).not.toHaveTextContent("and the full one");
    expect(rows[1]).toHaveTextContent("Queued to send now");
    expect(rows[1]).toHaveTextContent("Stop and rename");
    const composer = screen.getByTestId("graduation-steer-composer");
    expect(composer.compareDocumentPosition(rows[0]) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("RSG-FR-FWUN: Withdraw invokes withdraw graduation steering with the entry, and the run is read again", async () => {
    const onAnswered = vi.fn();
    render(<RunSteering run={live({ steering: log })} onAnswered={onAnswered} />);
    const rows = screen.getAllByTestId("graduation-steering-pending");
    await userEvent.click(within(rows[1]).getByRole("button", { name: "Withdraw “Stop and rename”" }));
    expect(invoked).toHaveBeenCalledWith("withdraw_graduation_steering", {
      runId: "r1",
      steeringId: "st-3",
    });
    await waitFor(() => expect(onAnswered).toHaveBeenCalledTimes(1));
  });

  it("RSG-FR-FWUN: a refused withdrawal says why in words and reads the run again", async () => {
    withdraw = () => Promise.reject("not_queued");
    const onAnswered = vi.fn();
    render(<RunSteering run={live({ steering: log })} onAnswered={onAnswered} />);
    await userEvent.click(screen.getAllByRole("button", { name: /^Withdraw/ })[0]);
    expect(await screen.findByRole("alert")).toHaveTextContent("already sent or ended");
    expect(onAnswered).toHaveBeenCalledTimes(1);
  });
});

describe("the Author steering section (RSG-FR-ERBM)", () => {
  it("RSG-FR-ERBM: the section is collapsed by default and its heading counts the entries", () => {
    const log = [entry({ id: "st-1" }), entry({ id: "st-2", state: "delivered" }), entry({ id: "st-3", state: "withdrawn" })];
    render(<RunSteering run={live({ steering: log })} onAnswered={() => {}} />);
    const section = screen.getByTestId("graduation-author-steering");
    expect(section.tagName).toBe("DETAILS");
    expect(section).not.toHaveAttribute("open");
    expect(within(section).getByText("Author steering · 3")).toBeInTheDocument();
  });

  it("RSG-FR-ERBM, RSG-FR-FWUN: an entry of the default agent names its sender by nickname, also while it is queued", () => {
    publishProjectAgents([
      { agent: { id: "gerald", nickname: "Ada" }, scope: "builtin", availability: { available: true } },
    ] as unknown as ProjectAgent[]);
    const log = [entry({ id: "st-1", by: "maintainer" }), entry({ id: "st-2", by: "author" })];
    render(<RunSteering run={live({ steering: log })} onAnswered={() => {}} />);
    const [first, second] = screen.getAllByTestId("graduation-author-steering-entry");
    expect(first).toHaveTextContent("from Ada");
    expect(second).not.toHaveTextContent("Ada");
    const [queued] = screen.getAllByTestId("graduation-steering-pending");
    expect(queued).toHaveTextContent("from Ada");
  });

  it("RSG-FR-ERBM: each entry shows its time, mode, state, turn and pass, and its whole text escaped", () => {
    const log = [
      entry({
        id: "st-1",
        mode: "interrupt",
        state: "delivered",
        turnKind: "review",
        pass: 2,
        text: "First line\n<b>not bold</b> & more",
        deliveredAt: "2026-12-18T10:00:02Z",
      }),
      entry({ id: "st-2", mode: "after_step", state: "undelivered" }),
      entry({ id: "st-3", state: "withdrawn" }),
      entry({ id: "st-4", state: "queued" }),
    ];
    render(<RunSteering run={makeRun("r1", "working", { steering: log })} onAnswered={() => {}} />);
    const items = screen.getAllByTestId("graduation-author-steering-entry");
    expect(items).toHaveLength(4);
    const [first, second, third, fourth] = items;
    expect(within(first).getByText((_, el) => el?.tagName === "TIME")).toHaveAttribute(
      "dateTime",
      "2026-12-18T10:00:00Z",
    );
    expect(first).toHaveTextContent("Send now");
    expect(first).toHaveTextContent("Delivered");
    expect(first).toHaveTextContent("Review turn, pass 2");
    expect(first).toHaveTextContent("First line <b>not bold</b> & more");
    expect(first.querySelector("b")).toBeNull();
    expect(second).toHaveTextContent("After current step");
    expect(second).toHaveTextContent("Not delivered");
    expect(second).toHaveTextContent("Work turn, pass 1");
    expect(third).toHaveTextContent("Withdrawn");
    expect(fourth).toHaveTextContent("Queued");
  });

  it("RSG-FR-ERBM: a run with no steering shows no section", () => {
    render(<RunSteering run={live()} onAnswered={() => {}} />);
    expect(screen.queryByTestId("graduation-author-steering")).toBeNull();
  });
});

describe("the reload after a steering change (RSG-FR-OMHT)", () => {
  it("RSG-FR-OMHT, GRU-FR-UEYS, GRU-FR-XGJH: a change of the selected run reloads it, updates the rows and the section, and keeps the composer text", async () => {
    const turn = {
      logs: makeLogs({ activity: [{ phaseId: "working", pass: 1 }] }),
      checkpoint: { pass: 1 } as never,
    };
    queue = makeQueue([
      { ...live({ steering: [entry({ id: "st-1", text: "Cover the empty case" })] }), ...turn } as GraduationRun,
    ]);
    // Fake timers go in before the render, so no timer of the first load runs
    // in real time beside the coalesced reload below.
    vi.useFakeTimers();
    render(<GraduationRuns />);
    const region = await vi.waitFor(() => screen.getByRole("region", { name: "The selected run" }));
    await vi.waitFor(() => expect(region.dataset.run).toBe("r1"));
    await vi.waitFor(() => screen.getByText("Editing the parser"));
    const composer = await vi.waitFor(() => within(region).getByTestId("graduation-steer-composer"));
    const strip = within(region).getByTestId("run-pass-strip");
    const timeline = within(region).getByTestId("run-timeline");
    expect(strip.compareDocumentPosition(composer) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(composer.compareDocumentPosition(timeline) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(within(region).getAllByTestId("graduation-steering-pending")).toHaveLength(1);
    fireEvent.change(within(region).getByRole("textbox"), { target: { value: "Half written" } });

    const handlers = listened.mock.calls
      .filter(([name]) => name === GRADUATION_STEERING_CHANGED)
      .map(([, handler]) => handler as (event: unknown) => void);
    expect(handlers.length).toBeGreaterThan(0);
    queue = makeQueue([
      {
        ...live({
          steering: [
            entry({ id: "st-1", text: "Cover the empty case", state: "delivered" }),
            entry({ id: "st-2", text: "Then the full case" }),
          ],
        }),
        ...turn,
      } as GraduationRun,
    ]);
    await act(async () => {
      for (const handler of handlers) {
        handler({ payload: { runId: "r1", steeringId: "st-1", state: "delivered" } });
      }
      vi.advanceTimersByTime(COALESCE_MS + 1);
    });
    await vi.waitFor(() =>
      expect(within(region).getByText("Author steering · 2")).toBeInTheDocument(),
    );
    const rows = within(region).getAllByTestId("graduation-steering-pending");
    expect(rows).toHaveLength(1);
    expect(rows[0]).toHaveTextContent("Then the full case");
    expect(within(region).getByRole("textbox")).toHaveValue("Half written");
  });
});
