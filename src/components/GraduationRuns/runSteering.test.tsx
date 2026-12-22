/**
 * The run steering part of the run region
 * (`../../../specifications/ui/RSG-run-steering.md` RSG-FR-JKVA, RSG-FR-YKGB,
 * RSG-FR-VQDN, RSG-FR-GTLH; `GRU-graduation-runs.md` GRU-FR-UEYS).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { makeActivityEntry, makeLogPage, makeLogs, makeQueue, makeRun } from "../../test/graduationFixtures";
import type { GraduationRun, LiveTurn, PendingPermission } from "../../types";
import { resetAppPreferencesCache } from "../../state/appPreferences";
import { forgetEveryDraft } from "../../state/escalationDrafts";
import { forgetEverything } from "../../state/graduationSelection";
import { resetLogBufferForTest } from "../../logging";
import { COALESCE_MS } from "../../state/graduation";
import { GRADUATION_STEERING_CHANGED } from "../../steeringEvents";
import { GraduationRuns } from ".";
import { backendChipText, RunSteering } from "./runSteering";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

const invoked = vi.mocked(invoke);
const listened = vi.mocked(listen);

/** How the next permission answer settles, where a test sets it. */
let answer: () => Promise<unknown>;
let queue = makeQueue([]);

beforeEach(() => {
  resetLogBufferForTest();
  resetAppPreferencesCache();
  forgetEverything();
  forgetEveryDraft();
  queue = makeQueue([]);
  answer = () => Promise.resolve(makeRun("r1", "working"));
  invoked.mockReset();
  invoked.mockImplementation((command: string, args?: unknown) => {
    switch (command) {
      case "append_log_records":
        return Promise.resolve(undefined);
      case "answer_graduation_permission":
        return answer();
      case "list_graduation_queue":
        return Promise.resolve(queue);
      case "load_app_preferences":
        return Promise.resolve({ graduationRailWidthFraction: 0.2 });
      case "list_work_streams":
        return Promise.resolve([]);
      case "read_graduation_logs": {
        const kinds = (args as { kinds?: string[] }).kinds ?? [];
        if (kinds[0] === "message") {
          const entry = makeActivityEntry(7, "", { kind: "message", run_id: "r1" });
          (entry.record as Record<string, unknown>).summary = "Editing the parser";
          return Promise.resolve(makeLogPage({ status: "available", entries: [entry] }));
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
  turnKind: "review",
  backend: {
    kind: "protocol",
    backendId: "pab-1",
    name: "Gemini coder",
    protocol: "acp",
    transport: "acp_websocket",
  },
  steerable: true,
};

const execute: PendingPermission = {
  id: "p1",
  title: 'Run "pnpm test"',
  kind: "execute",
  paths: [],
  command: "pnpm test",
  options: [
    { optionId: "once", name: "Allow once", kind: "allow_once" },
    { optionId: "always", name: "Always allow", kind: "allow_always" },
    { optionId: "no", name: "Reject", kind: "reject_once" },
  ],
  requestedAt: "2026-12-18T10:00:00Z",
};

const edit: PendingPermission = {
  id: "p2",
  title: "Edit the parser",
  kind: "edit",
  paths: ["src/parser.rs", "src/lexer.rs"],
  options: [
    { optionId: "never", name: "Never", kind: "reject_always" },
    { optionId: "yes", name: "Yes", kind: "allow_once" },
  ],
  requestedAt: "2026-12-18T10:00:01Z",
};

const asking = (permissions: PendingPermission[] = [execute]): GraduationRun =>
  makeRun("r1", "working", { liveTurn: acpTurn, pendingPermissions: permissions });

describe("the backend chip (RSG-FR-JKVA)", () => {
  it("RSG-FR-JKVA: the chip reads the stage and the backend", () => {
    expect(
      backendChipText({ turnKind: "work", backend: { kind: "cli", vendor: "claude_code" }, steerable: false }),
    ).toBe("Work · Claude Code");
    expect(backendChipText(acpTurn)).toBe("Review · ACP · Gemini coder (WebSocket)");
    expect(
      backendChipText({
        turnKind: "work",
        backend: { kind: "protocol", backendId: "b", name: "Acme", protocol: "a2a", transport: "a2a_jsonrpc" },
        steerable: true,
      }),
    ).toBe("Work · A2A · Acme");
  });

  it("RSG-FR-JKVA: a run with a live turn shows the chip, and a run without one shows no part", () => {
    const { rerender } = render(<RunSteering run={asking([])} onAnswered={() => {}} />);
    expect(screen.getByTestId("graduation-backend-chip")).toHaveTextContent(
      "Review · ACP · Gemini coder (WebSocket)",
    );
    rerender(<RunSteering run={makeRun("r1", "working")} onAnswered={() => {}} />);
    expect(screen.queryByTestId("graduation-run-steering")).toBeNull();
  });
});

describe("the permission cards (RSG-FR-YKGB, RSG-FR-VQDN, RSG-FR-GTLH)", () => {
  it("RSG-FR-YKGB: a card shows the heading, the title and kind, the command or the paths, and the options in order", () => {
    render(<RunSteering run={asking([execute, edit])} onAnswered={() => {}} />);
    const cards = screen.getAllByTestId("graduation-permission");
    expect(cards).toHaveLength(2);
    const [first, second] = cards;
    expect(within(first).getByRole("heading")).toHaveTextContent("The agent asks for permission");
    expect(first).toHaveAccessibleName("The agent asks for permission");
    expect(within(first).getByTestId("graduation-permission-title")).toHaveTextContent('Run "pnpm test"');
    expect(first).toHaveTextContent("· execute");
    expect(within(first).getByTestId("graduation-permission-command")).toHaveTextContent("pnpm test");
    expect(within(first).getAllByRole("button").map((b) => b.textContent)).toEqual([
      "Allow once",
      "Always allow",
      "Reject",
    ]);
    const paths = within(within(second).getByTestId("graduation-permission-paths")).getAllByRole(
      "listitem",
    );
    expect(paths.map((item) => item.textContent)).toEqual(["src/parser.rs", "src/lexer.rs"]);
    expect(within(second).queryByTestId("graduation-permission-command")).toBeNull();
    expect(within(second).getAllByRole("button").map((b) => b.textContent)).toEqual(["Never", "Yes"]);
  });

  it("RSG-FR-VQDN: allow kinds are primary or secondary allow buttons, reject kinds are reject buttons", () => {
    render(<RunSteering run={asking()} onAnswered={() => {}} />);
    const [once, always, reject] = screen.getAllByRole("button");
    expect(once).toHaveClass("btn--primary");
    expect(always).toHaveClass("btn--default");
    expect(always).toHaveAttribute("data-tone", "allow_secondary");
    expect(reject).toHaveClass("btn--danger");
  });

  it("RSG-FR-VQDN: an option sends its request id and option id, and the buttons stay disabled until it settles", async () => {
    let settle: (run: GraduationRun) => void = () => {};
    answer = () => new Promise((resolve) => (settle = resolve));
    const onAnswered = vi.fn();
    render(<RunSteering run={asking()} onAnswered={onAnswered} />);
    await userEvent.click(screen.getByRole("button", { name: "Always allow" }));
    expect(invoked).toHaveBeenCalledWith("answer_graduation_permission", {
      runId: "r1",
      requestId: "p1",
      optionId: "always",
    });
    const card = screen.getByTestId("graduation-permission");
    for (const button of within(card).getAllByRole("button")) expect(button).toBeDisabled();
    settle(makeRun("r1", "working"));
    await waitFor(() => expect(onAnswered).toHaveBeenCalledTimes(1));
    expect(
      invoked.mock.calls.filter(([command]) => command === "answer_graduation_permission"),
    ).toHaveLength(1);
  });

  it("RSG-FR-GTLH: a request that is no longer pending loses its card and shows one line", async () => {
    answer = () => Promise.reject("permission_not_pending");
    const onAnswered = vi.fn();
    render(<RunSteering run={asking([execute, edit])} onAnswered={onAnswered} />);
    const first = screen.getAllByTestId("graduation-permission")[0];
    await userEvent.click(within(first).getByRole("button", { name: "Allow once" }));
    expect(await screen.findByTestId("graduation-permission-ended")).toHaveTextContent(
      "This permission request ended",
    );
    expect(screen.getAllByTestId("graduation-permission")).toHaveLength(1);
    expect(screen.getByTestId("graduation-permission-title")).toHaveTextContent("Edit the parser");
    expect(onAnswered).toHaveBeenCalled();
  });

  it("RSG-FR-VQDN: another refusal keeps the card, says why, and enables the buttons again", async () => {
    answer = () => Promise.reject("unknown_option");
    render(<RunSteering run={asking()} onAnswered={() => {}} />);
    await userEvent.click(screen.getByRole("button", { name: "Reject" }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    const card = screen.getByTestId("graduation-permission");
    for (const button of within(card).getAllByRole("button")) expect(button).toBeEnabled();
    expect(screen.queryByTestId("graduation-permission-ended")).toBeNull();
  });
});

describe("the run steering part in the run region (GRU-FR-UEYS)", () => {
  it("GRU-FR-UEYS, RSG-FR-GTLH: the part stands between the pass strip and the timeline, and the condition line says the run waits", async () => {
    const turn = {
      logs: makeLogs({ activity: [{ phaseId: "working", pass: 1 }] }),
      checkpoint: { pass: 1 } as never,
    };
    queue = makeQueue([{ ...asking(), ...turn } as GraduationRun]);
    render(<GraduationRuns />);
    const region = await screen.findByRole("region", { name: "The selected run" });
    await waitFor(() => expect(region.dataset.run).toBe("r1"));
    const part = await within(region).findByTestId("graduation-run-steering");
    const strip = within(region).getByTestId("run-pass-strip");
    const timeline = within(region).getByTestId("run-timeline");
    expect(strip.compareDocumentPosition(part) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(part.compareDocumentPosition(timeline) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(within(part).getByTestId("graduation-backend-chip")).toBeInTheDocument();
    expect(within(part).getByTestId("graduation-permission")).toBeInTheDocument();
    expect(region).toHaveTextContent("waiting for your permission");
  });
});

describe("the steering event (GRU-FR-XGJH)", () => {
  it("GRU-FR-XGJH: a steering change of the selected run reloads it, and one of another run reloads nothing", async () => {
    // Fake timers go in before the render, so no timer of the first load runs
    // in real time while the test counts the reads.
    vi.useFakeTimers();
    queue = makeQueue([asking(), makeRun("r2", "queued")]);
    render(<GraduationRuns />);
    const region = await vi.waitFor(() => screen.getByRole("region", { name: "The selected run" }));
    await vi.waitFor(() => expect(region.dataset.run).toBe("r1"));
    const handlers = listened.mock.calls
      .filter(([name]) => name === GRADUATION_STEERING_CHANGED)
      .map(([, handler]) => handler as (event: unknown) => void);
    expect(handlers.length).toBeGreaterThan(0);
    const listings = () =>
      invoked.mock.calls.filter(([command]) => command === "list_graduation_queue").length;
    // Every timer of the first load runs before the count starts.
    await act(async () => {
      await vi.runOnlyPendingTimersAsync();
    });
    const before = listings();
    const steer = async (runId: string) => {
      await act(async () => {
        for (const handler of handlers) {
          handler({ payload: { runId, steeringId: "st-1", state: "queued" } });
        }
        vi.advanceTimersByTime(COALESCE_MS + 1);
      });
    };
    await steer("r2");
    expect(listings()).toBe(before);
    await steer("r1");
    expect(listings()).toBe(before + 1);
  });
});
