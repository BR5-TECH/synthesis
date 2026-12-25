/**
 * The batch decision (`BTD-batch-decision.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners: Record<string, ((event: { payload: unknown }) => void)[]> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => {
      listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler);
    };
  }),
}));
const logInfo = vi.fn();
vi.mock("../../logging", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../logging")>();
  return { ...actual, logInfo: (...args: Parameters<typeof actual.logInfo>) => (logInfo(...args), actual.logInfo(...args)) };
});

import { resetLogBufferForTest } from "../../logging";
import { resetAgentRegistry } from "../../state/agentRegistry";
import { batchDecisionRequest, openBatchDecision, resetBatchDecisionForTest } from "../../state/batchDecision";
import { resetDiscussionColumns } from "../../state/discussionColumn";
import { resetToasts } from "../../state/toasts";
import { factoryState, item, PLAN_DOC, spend } from "../../test/factoryFixtures";
import type { FactoryState, Spend, StartResult } from "../../types";
import { BatchDecisionHost } from "./BatchDecision";

const DOC = {
  ...PLAN_DOC,
  items: [
    ...PLAN_DOC.items.map((i) => (i.id === "t1" ? { ...i, footprint: ["src/eligibility.rs"] } : i)),
    { id: "t5", kind: "task" as const, name: "Card scan", parentId: "f1" },
  ],
};

let state: FactoryState;
let milestoneSpend: Spend;
let startResult: StartResult;

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);
const emit = (name: string, payload: unknown = {}) => (listeners[name] ?? []).forEach((h) => h({ payload }));

beforeEach(() => {
  resetLogBufferForTest();
  resetBatchDecisionForTest();
  resetDiscussionColumns();
  resetAgentRegistry();
  resetToasts();
  logInfo.mockClear();
  for (const k in listeners) delete listeners[k];
  state = factoryState({
    items: [
      item("f1", "feature", { hld: ["FA-5"], changeRequest: null }),
      item("t1", "task", { hld: ["FA-5"] }),
      item("t2", "task", { hld: ["FA-5"], profiles: { implementation: "codex", review: null } }),
      item("t5", "task", { hld: ["FA-5"], status: "waiting", waitsOn: ["t1"] }),
    ],
    order: ["t1", "t2", "t5"],
  });
  milestoneSpend = spend({ scope: { kind: "milestone", itemId: "m1" }, limit: { money: 120, tokens: null } });
  startResult = { started: ["t1"], held: ["t2"], refused: [] };
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "get_factory_state":
        return Promise.resolve(structuredClone(state));
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(DOC), checksum: "c" });
      case "get_graduation_capacity":
        return Promise.resolve({ limit: 2, inUse: 1, waitingForSlot: [] });
      case "load_project_config":
        return Promise.resolve({ graduationPassBudget: 3 });
      case "get_project_agentic_stage_integrations":
        return Promise.resolve({
          work: { vendor: "claude_code", resolution: "inherited", overrideVendor: null },
          review: { vendor: "codex", resolution: "inherited", overrideVendor: null },
          choosable: ["claude_code", "codex"],
        });
      case "preview_queue_change":
        // BTD-FR-DASO: the empty change reads the overlaps of the plan, and no added overlap.
        return Promise.resolve({ order: state.order, overlaps: [{ items: ["t2", "t1"], paths: ["src/eligibility.rs"] }], addedOverlaps: [], removedOverlaps: [], approvalsReset: [] });
      case "load_factory_spend":
        return Promise.resolve(milestoneSpend);
      case "open_draft":
        return Promise.resolve({ id: "x", name: "Run to the next gate", promptPath: "p.md", status: "active", createdAt: "", updatedAt: "" });
      case "load_draft_file_contents":
        return Promise.resolve({ body: "", checksum: "c" });
      case "start_factory_runs":
        return Promise.resolve(startResult);
      case "get_factory_discussion_context":
        return Promise.resolve({ slot: "floor", agent: null, entries: [{ kind: "isolation", label: "no source code", ref: null }] });
      case "list_discussions":
      case "list_project_agents":
      case "list_agent_turns":
        return Promise.resolve([]);
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
});
afterEach(cleanup);

async function openModal(ids = ["t1", "t2", "t5"]) {
  openBatchDecision(ids);
  render(<BatchDecisionHost />);
  return screen.findByTestId("batch-decision");
}

describe("the batch decision", () => {
  it("BTD-FR-ZBAB, BTD-FR-GKYS, BTD-FR-UKLN, BTD-FR-UXFX: a modal over the window, titled for its rows, with the autonomy line", async () => {
    await openModal();
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveClass("modal");
    expect(within(dialog).getByRole("heading")).toHaveTextContent("Start 3 approved change requests?");
    expect(screen.getByTestId("btd-autonomy")).toHaveTextContent("Batch for this decision only. The project stays at Step by step.");
  });

  it("BTD-FR-YTRB, BTD-FR-ONVV, BTD-FR-PLJR: four fact cells from the spend, the capacity, and the project config", async () => {
    await openModal();
    await waitFor(() => expect(screen.getByTestId("btd-spend")).toHaveTextContent("$41.20"));
    expect(screen.getByTestId("btd-spend")).toHaveTextContent("Spent · Beta");
    expect(screen.getByTestId("btd-spend")).toHaveTextContent("1 run counts in tokens alone");
    expect(screen.getByTestId("btd-limit")).toHaveTextContent("$120.00");
    await waitFor(() => expect(screen.getByTestId("btd-concurrency")).toHaveTextContent("2 parallel"));
    expect(screen.getByTestId("btd-concurrency")).toHaveTextContent("1 slots in use");
    await waitFor(() => expect(screen.getByTestId("btd-pass-budget")).toHaveTextContent("3 each"));
    expect(calls("load_factory_spend")).toContainEqual({ scope: { kind: "milestone", itemId: "m1" } });
  });

  it("BTD-FR-LYVK, BTD-FR-MICJ: one row for each change request with its agents, its start, and its areas", async () => {
    await openModal();
    const t1 = await screen.findByTestId("btd-row-t1");
    await waitFor(() => expect(t1).toHaveTextContent("Claude Code"));
    expect(t1).toHaveTextContent("FA-5 T1");
    expect(t1).toHaveTextContent("src/eligibility.rs");
    expect(t1).toHaveTextContent("now");
    expect(screen.getByTestId("btd-row-t2")).toHaveTextContent("Codex");
    await waitFor(() => expect(screen.getByTestId("btd-row-t2")).toHaveTextContent("held"));
    expect(screen.getByTestId("btd-row-t5")).toHaveTextContent("after T1 merges");
  });

  it("BTD-FR-DASO, BTD-FR-TGXF: an overlap line holds the later task by default, and Run both lets it start", async () => {
    await openModal();
    // The free slots come from the capacity read: wait for it before the start column is read.
    await waitFor(() => expect(screen.getByTestId("btd-concurrency")).toHaveTextContent("2 parallel"));
    const line = await screen.findByTestId("btd-overlap-t1>t2");
    expect(line).toHaveTextContent("T1 and T2 have no edge, but both change src/eligibility.rs.");
    expect(within(line).getByRole("radio", { name: "Hold T2 until T1 merges" })).toBeChecked();
    await userEvent.click(within(line).getByRole("radio", { name: "Run both, resolve in the pull requests" }));
    // One slot is free: T1 takes it, and T2 waits for a slot.
    expect(screen.getByTestId("btd-row-t2")).toHaveTextContent("when a slot is free");
  });

  it("BTD-FR-YIZK, BTD-FR-VGSF, BTD-FR-TNHE, BTD-FR-VXTV: the primary action starts every row once with the held rows, and closes", async () => {
    await openModal();
    await waitFor(() => expect(screen.getByTestId("btd-concurrency")).toHaveTextContent("2 parallel"));
    await screen.findByTestId("btd-overlap-t1>t2");
    expect(screen.getByText("Spend is reported after each turn.")).toBeInTheDocument();
    const start = screen.getByTestId("btd-start");
    await waitFor(() => expect(start).toHaveTextContent("Start 2 now, hold 1"));
    await userEvent.click(start);
    expect(calls("start_factory_runs")).toEqual([{ itemIds: ["t1", "t2", "t5"], hold: [{ itemId: "t2", until: ["t1"] }] }]);
    await waitFor(() => expect(batchDecisionRequest()).toBeNull());
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "factory batch started", { started: 1, queued: 0, held: 1, refused: 0 });
  });

  it("BTD-FR-XZFB: each refused item says why under its row, and the modal stays open", async () => {
    startResult = { started: ["t1"], held: [], refused: [{ itemId: "t5", reason: "waiting" }] };
    await openModal();
    await waitFor(() => expect(screen.getByTestId("btd-concurrency")).toHaveTextContent("2 parallel"));
    await screen.findByTestId("btd-overlap-t1>t2");
    await userEvent.click(screen.getByTestId("btd-start"));
    expect(await within(screen.getByTestId("btd-row-t5")).findByRole("alert")).toHaveTextContent("waits for another task");
    expect(batchDecisionRequest()).not.toBeNull();
  });

  it("BTD-FR-IPIW: while the Factory is paused, the start is disabled and a line names who paused it", async () => {
    state.paused = { reason: "author", at: "x" };
    await openModal();
    expect(await screen.findByTestId("btd-paused")).toHaveTextContent("New runs are paused by you.");
    expect(screen.getByTestId("btd-start")).toBeDisabled();
    expect(screen.queryByRole("button", { name: /Resume/ })).toBeNull();
  });

  it("BTD-FR-SCMZ: a reached limit disables the start and names the limit", async () => {
    milestoneSpend = { ...milestoneSpend, reached: true };
    await openModal();
    expect(await screen.findByTestId("btd-limit-reached")).toHaveTextContent("Beta reached its limit of $120.00.");
    expect(screen.getByTestId("btd-start")).toBeDisabled();
  });

  it("BTD-FR-FXAZ, FFL-FR-GXXV: the header toggle widens the modal and hosts the discussion of the surface batch; the shown state lasts while the modal is open", async () => {
    await openModal();
    await userEvent.click(screen.getByTestId("btd-discussion-toggle"));
    expect(await screen.findByTestId("btd-discussion")).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toHaveClass("fac-btd--discussion");
    await waitFor(() =>
      expect(calls("get_factory_discussion_context")[0]).toMatchObject({ target: { kind: "factory", surface: "batch", subject: "m1" } }),
    );
    // A new opening of the modal starts with the discussion hidden.
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByTestId("batch-decision")).toBeNull());
    act(() => openBatchDecision(["t1"]));
    await screen.findByTestId("batch-decision");
    expect(screen.queryByTestId("btd-discussion")).toBeNull();
    expect(screen.getByTestId("btd-discussion-toggle")).toHaveAttribute("aria-pressed", "false");
  });

  it("BTD-FR-ACUE: Escape cancels", async () => {
    await openModal();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(batchDecisionRequest()).toBeNull());
    expect(calls("start_factory_runs")).toHaveLength(0);
  });

  it("BTD-FR-ICUG: the facts are read again on factory changed, and the hold choices stay", async () => {
    await openModal();
    const line = await screen.findByTestId("btd-overlap-t1>t2");
    await userEvent.click(within(line).getByRole("radio", { name: "Run both, resolve in the pull requests" }));
    const reads = calls("get_graduation_capacity").length;
    act(() => emit("factory-changed", { revision: "rev-1" }));
    await waitFor(() => expect(calls("get_graduation_capacity").length).toBeGreaterThan(reads));
    expect(within(screen.getByTestId("btd-overlap-t1>t2")).getByRole("radio", { name: "Run both, resolve in the pull requests" })).toBeChecked();
  });

  it("BTD-FR-UKLN, BTD-FR-YIZK: one change request is named in the title and starts with Start", async () => {
    await openModal(["t1"]);
    await waitFor(() => expect(screen.getByRole("heading")).toHaveTextContent("Start Run to the next gate?"));
    expect(screen.getByTestId("btd-start")).toHaveTextContent(/^Start$/);
  });
});

describe("one overlay at a time", () => {
  it("SNV-FR-56, SCH-FR-BMTH: the search key closes the batch decision, so the search overlay opens in its place", async () => {
    await openModal();
    const mac = /Mac/.test(navigator.platform);
    await userEvent.keyboard(mac ? "{Meta>}k{/Meta}" : "{Control>}k{/Control}");
    await waitFor(() => expect(batchDecisionRequest()).toBeNull());
    expect(screen.queryByTestId("batch-decision")).toBeNull();
    expect(calls("start_factory_runs")).toEqual([]);
  });

  it("SNV-FR-56: another key leaves the batch decision open", async () => {
    await openModal();
    await userEvent.keyboard("k");
    expect(batchDecisionRequest()).not.toBeNull();
    expect(screen.getByTestId("batch-decision")).toBeInTheDocument();
  });
});

