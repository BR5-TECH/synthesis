/**
 * Focus and announcements of the run steering part
 * (`../../../specifications/ui/RSG-run-steering.md` RSG-FR-YKGB, RSG-FR-VQDN,
 * RSG-FR-GTLH, RSG-FR-FWUN, and its non-functional requirements): focus does
 * not drop to the document body when a card or a pending row goes away, and a
 * new permission card is announced once.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";

import { makeRun } from "../../test/graduationFixtures";
import type { GraduationRun, LiveTurn, PendingPermission, SteeringEntry } from "../../types";
import { resetLogBufferForTest } from "../../logging";
import { RunSteering } from "./runSteering";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invoked = vi.mocked(invoke);

/** How the next answer and the next withdrawal settle, where a test sets it. */
let answer: () => Promise<unknown>;
let withdraw: () => Promise<unknown>;

beforeEach(() => {
  resetLogBufferForTest();
  answer = () => Promise.resolve(makeRun("r1", "working"));
  withdraw = () => Promise.resolve(undefined);
  invoked.mockReset();
  invoked.mockImplementation((command: string) => {
    switch (command) {
      case "append_log_records":
        return Promise.resolve(undefined);
      case "answer_graduation_permission":
        return answer();
      case "withdraw_graduation_steering":
        return withdraw();
      default:
        return Promise.reject(new Error(`unexpected command ${command}`));
    }
  });
});

afterEach(() => {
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

const a2aTurn: LiveTurn = {
  turnKind: "work",
  backend: {
    kind: "protocol",
    backendId: "pab-2",
    name: "Acme",
    protocol: "a2a",
    transport: "a2a_jsonrpc",
  },
  steerable: false,
};

const execute: PendingPermission = {
  id: "p1",
  title: 'Run "pnpm test"',
  kind: "execute",
  paths: [],
  command: "pnpm test",
  options: [
    { optionId: "once", name: "Allow once", kind: "allow_once" },
    { optionId: "no", name: "Reject", kind: "reject_once" },
  ],
  requestedAt: "2026-12-18T10:00:00Z",
};

const edit: PendingPermission = {
  id: "p2",
  title: "Edit the parser",
  kind: "edit",
  paths: ["src/parser.rs"],
  options: [
    { optionId: "never", name: "Never", kind: "reject_always" },
    { optionId: "yes", name: "Yes", kind: "allow_once" },
  ],
  requestedAt: "2026-12-18T10:00:01Z",
};

const entry = (id: string, text: string): SteeringEntry => ({
  id,
  text,
  mode: "after_step",
  state: "queued",
  turnKind: "work",
  pass: 1,
  submittedAt: "2026-12-18T10:00:00Z",
  deliveredAt: null,
});

const run = (over: Partial<GraduationRun> = {}): GraduationRun =>
  makeRun("r1", "working", { liveTurn: acpTurn, ...over });

const field = () => screen.getByRole("textbox", { name: "Message to the agent" });
const cards = () => screen.getAllByTestId("graduation-permission");
const announcement = () => screen.getByTestId("graduation-permission-announcement");

describe("focus after a permission answer (RSG-FR-VQDN, RSG-FR-GTLH)", () => {
  it("RSG-FR-VQDN: an accepted answer moves focus to the first button of the next card", async () => {
    const user = userEvent.setup();
    const { rerender } = render(
      <RunSteering run={run({ pendingPermissions: [execute, edit] })} onAnswered={() => {}} />,
    );
    await user.click(within(cards()[0]).getByRole("button", { name: "Allow once" }));
    const next = within(cards()[1]).getByRole("button", { name: "Never" });
    await waitFor(() => expect(next).toHaveFocus());
    // The reload removes the answered card, and focus stays where it is.
    rerender(<RunSteering run={run({ pendingPermissions: [edit] })} onAnswered={() => {}} />);
    expect(screen.getByRole("button", { name: "Never" })).toHaveFocus();
  });

  it("RSG-FR-VQDN: an accepted answer of the last card moves focus to the composer field", async () => {
    const user = userEvent.setup();
    const { rerender } = render(
      <RunSteering run={run({ pendingPermissions: [execute] })} onAnswered={() => {}} />,
    );
    await user.click(screen.getByRole("button", { name: "Reject" }));
    await waitFor(() => expect(field()).toHaveFocus());
    rerender(<RunSteering run={run()} onAnswered={() => {}} />);
    expect(field()).toHaveFocus();
  });

  it("RSG-FR-VQDN: with no card and no composer left, focus goes to the run steering part", async () => {
    const user = userEvent.setup();
    render(
      <RunSteering
        run={run({ liveTurn: a2aTurn, pendingPermissions: [execute] })}
        onAnswered={() => {}}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Allow once" }));
    await waitFor(() => expect(screen.getByTestId("graduation-run-steering")).toHaveFocus());
    expect(document.activeElement).not.toBe(document.body);
  });

  it("RSG-FR-GTLH: a request that ended moves focus to the first button of the next card", async () => {
    answer = () => Promise.reject("permission_not_pending");
    const user = userEvent.setup();
    render(<RunSteering run={run({ pendingPermissions: [execute, edit] })} onAnswered={() => {}} />);
    await user.click(within(cards()[0]).getByRole("button", { name: "Allow once" }));
    await screen.findByTestId("graduation-permission-ended");
    expect(cards()).toHaveLength(1);
    await waitFor(() => expect(screen.getByRole("button", { name: "Never" })).toHaveFocus());
  });

  it("RSG-FR-VQDN: another refusal gives focus back to the chosen option when the buttons are enabled again", async () => {
    let refuse: (reason: string) => void = () => {};
    answer = () => new Promise((_, fail) => (refuse = fail));
    const user = userEvent.setup();
    render(<RunSteering run={run({ pendingPermissions: [execute, edit] })} onAnswered={() => {}} />);
    const reject = within(cards()[0]).getByRole("button", { name: "Reject" });
    // A click that gives the button no focus, as in WebKit: focus is on the body.
    fireEvent.click(reject);
    expect(document.activeElement).toBe(document.body);
    refuse("unknown_option");
    await screen.findByRole("alert");
    await waitFor(() => expect(reject).toBeEnabled());
    await waitFor(() => expect(reject).toHaveFocus());
  });
});

describe("focus that the author moved (RSG-FR-VQDN)", () => {
  it("RSG-FR-VQDN: an answer that settles while the author types in the composer leaves focus in the field", async () => {
    let settle: (value: GraduationRun) => void = () => {};
    answer = () => new Promise((resolve) => (settle = resolve));
    const onAnswered = vi.fn();
    const user = userEvent.setup();
    render(<RunSteering run={run({ pendingPermissions: [execute, edit] })} onAnswered={onAnswered} />);
    await user.click(within(cards()[0]).getByRole("button", { name: "Allow once" }));
    await user.click(field());
    settle(makeRun("r1", "working"));
    await waitFor(() => expect(onAnswered).toHaveBeenCalledTimes(1));
    expect(field()).toHaveFocus();
  });
});

describe("focus after a withdrawal (RSG-FR-FWUN)", () => {
  it("RSG-FR-FWUN: Withdraw moves focus to the next pending row, and the last one to the composer field", async () => {
    const user = userEvent.setup();
    const first = entry("st-1", "Cover the empty case");
    const second = entry("st-2", "Then the full case");
    const { rerender } = render(
      <RunSteering run={run({ steering: [first, second] })} onAnswered={() => {}} />,
    );
    await user.click(screen.getByRole("button", { name: "Withdraw “Cover the empty case”" }));
    const next = screen.getByRole("button", { name: "Withdraw “Then the full case”" });
    await waitFor(() => expect(next).toHaveFocus());

    rerender(
      <RunSteering
        run={run({ steering: [{ ...first, state: "withdrawn" }, second] })}
        onAnswered={() => {}}
      />,
    );
    expect(next).toHaveFocus();
    await user.click(next);
    await waitFor(() => expect(field()).toHaveFocus());
  });

  it("RSG-FR-FWUN: a refused withdrawal gives focus back to its Withdraw button", async () => {
    let refuse: (reason: string) => void = () => {};
    withdraw = () => new Promise((_, fail) => (refuse = fail));
    const user = userEvent.setup();
    render(<RunSteering run={run({ steering: [entry("st-1", "Cover the empty case")] })} onAnswered={() => {}} />);
    const button = screen.getByRole("button", { name: "Withdraw “Cover the empty case”" });
    // A click that gives the button no focus, as in WebKit: focus is on the body.
    fireEvent.click(button);
    expect(document.activeElement).toBe(document.body);
    refuse("not_queued");
    await screen.findByRole("alert");
    await waitFor(() => expect(button).toBeEnabled());
    await waitFor(() => expect(button).toHaveFocus());
  });

  it("RSG-FR-FWUN: a row that the reload removes while it holds focus gives focus to the composer field", () => {
    const queued = entry("st-1", "Cover the empty case");
    const { rerender } = render(<RunSteering run={run({ steering: [queued] })} onAnswered={() => {}} />);
    screen.getByRole("button", { name: "Withdraw “Cover the empty case”" }).focus();
    rerender(
      <RunSteering run={run({ steering: [{ ...queued, state: "delivered" }] })} onAnswered={() => {}} />,
    );
    expect(screen.queryByTestId("graduation-steering-pending")).toBeNull();
    expect(field()).toHaveFocus();
  });
});

describe("the announcement of a new card (RSG-FR-YKGB)", () => {
  it("RSG-FR-YKGB: a new card is announced once in a polite live region, and a new card later announces its own title", () => {
    const { rerender } = render(<RunSteering run={run()} onAnswered={() => {}} />);
    const region = announcement();
    expect(region).toHaveAttribute("aria-live", "polite");
    expect(region).toHaveAttribute("role", "status");
    expect(region).toBeEmptyDOMElement();

    rerender(<RunSteering run={run({ pendingPermissions: [execute] })} onAnswered={() => {}} />);
    expect(region).toHaveTextContent('The agent asks for permission: Run "pnpm test"');
    const said = region.firstElementChild;

    // A render with the same cards keeps the same text node: nothing is read again.
    rerender(<RunSteering run={run({ pendingPermissions: [execute] })} onAnswered={() => {}} />);
    expect(announcement()).toBe(region);
    expect(region.firstElementChild).toBe(said);

    rerender(<RunSteering run={run({ pendingPermissions: [execute, edit] })} onAnswered={() => {}} />);
    expect(region).toHaveTextContent("The agent asks for permission: Edit the parser");
    expect(region).not.toHaveTextContent("pnpm test");
    expect(region.firstElementChild).not.toBe(said);
  });

  it("RSG-FR-YKGB: cards that stand when the part appears are announced", () => {
    render(<RunSteering run={run({ pendingPermissions: [execute, edit] })} onAnswered={() => {}} />);
    expect(announcement()).toHaveTextContent(
      'The agent asks for permission: Run "pnpm test". The agent asks for permission: Edit the parser',
    );
  });
});
