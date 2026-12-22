/**
 * The ad-hoc rows of the work queue (`WQU-work-queue.md` WQU-FR-TSFA,
 * WQU-FR-IURY, WQU-FR-OPQG, WQU-FR-FTNV, WQU-FR-QVED).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { WorkQueue } from "./WorkQueue";
import { resetLogBufferForTest } from "../../logging";
import { resetToasts, visibleToasts } from "../../state/toasts";
import { factoryState, item, plan, spend } from "../../test/factoryFixtures";
import type { FactoryItem, FactoryState } from "../../types";

let approveAnswer: () => Promise<unknown>;

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  approveAnswer = () => Promise.resolve({});
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "approve_factory_item") return approveAnswer();
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});
afterEach(cleanup);

const adhoc = (id: string, extra: Partial<FactoryItem> = {}) =>
  item(id, "adhoc", { name: `Name of ${id}`, offHld: true, ...extra });

function renderQueue(items: FactoryItem[], milestoneId: string | null = "m1", order: string[] = []) {
  const base = factoryState();
  const state: FactoryState = { ...base, items: [...base.items, ...items], order: [...base.order, ...order] };
  const onRoute = vi.fn();
  const onReload = vi.fn();
  render(
    <WorkQueue
      state={{ data: state, error: null, loading: false, stale: false }}
      plan={{ data: plan(), error: null, loading: false, stale: false }}
      milestoneId={milestoneId}
      milestoneName="Beta"
      spend={{ data: spend(), error: null, loading: false, stale: false }}
      keep={() => true}
      showDelivered={false}
      onShowDelivered={() => undefined}
      onState={() => undefined}
      onReload={onReload}
      onRoute={onRoute}
    />,
  );
  return { onRoute, onReload };
}

describe("WorkQueue: ad-hoc rows", () => {
  it("WQU-FR-TSFA: each ad-hoc item is one row after the defects with its id, name, the mark off-HLD, and the status chip, in queue order", () => {
    renderQueue([adhoc("AH-1", { status: "ready" }), adhoc("AH-2", { status: "running", runs: ["r-2"], latestRun: { runId: "r-2", state: "working", pass: 2, phase: "work", proof: null } })], "m1", ["AH-2", "AH-1"]);
    const rows = screen.getAllByTestId(/^queue-adhoc-AH-\d$/);
    expect(rows.map((r) => r.getAttribute("data-testid"))).toEqual(["queue-adhoc-AH-2", "queue-adhoc-AH-1"]);
    const row = within(screen.getByTestId("queue-adhoc-AH-1"));
    expect(row.getByText("AH-1")).toBeInTheDocument();
    expect(row.getByText("Name of AH-1")).toBeInTheDocument();
    expect(row.getByText("off-HLD")).toBeInTheDocument();
    expect(screen.getByTestId("queue-chip-AH-1")).toHaveTextContent("ready");
    expect(screen.getByTestId("queue-chip-AH-2")).toHaveTextContent("pass 2");
    const all = screen.getByTestId("work-queue").querySelectorAll("[data-testid^='queue-lane-'], [data-testid^='queue-adhoc-']");
    expect(all[all.length - 1].getAttribute("data-testid")).toBe("queue-adhoc-AH-1");
  });

  it("WQU-FR-TSFA: the rows show whatever milestone is selected, also with none", () => {
    renderQueue([adhoc("AH-1")], null);
    expect(screen.getByTestId("queue-adhoc-AH-1")).toBeInTheDocument();
    cleanup();
    renderQueue([adhoc("AH-1")], "m2");
    expect(screen.getByTestId("queue-adhoc-AH-1")).toBeInTheDocument();
  });

  it("WQU-FR-IURY: an ad-hoc row cannot be dragged, has no keyboard move, and accepts no drop", async () => {
    const { onRoute } = renderQueue([adhoc("AH-1", { status: "ready" })], "m1", ["AH-1"]);
    const row = screen.getByTestId("queue-adhoc-AH-1");
    expect(row).not.toHaveAttribute("draggable");
    expect(row).not.toHaveAttribute("tabindex");
    fireEvent.keyDown(row, { key: "ArrowUp", altKey: true });
    const chip = screen.getByTestId("queue-chip-AH-1");
    fireEvent.dragStart(screen.getByTestId("queue-chip-t1"), { dataTransfer: { setData: vi.fn(), effectAllowed: "" } });
    fireEvent.drop(row);
    fireEvent.keyDown(chip, { key: "ArrowDown", altKey: true });
    expect(calls("preview_queue_change")).toEqual([]);
    expect(onRoute).not.toHaveBeenCalled();
  });

  it("WQU-FR-IURY: the chip opens the surface of its status on the terms of WQU-FR-KKBS", async () => {
    const run = (state: string, pullRequest: "open" | "closed" | null) => ({ runId: "r-1", state, pass: 1, phase: "work" as const, proof: null, pullRequest });
    const { onRoute } = renderQueue(
      [
        adhoc("AH-1", { status: "awaiting_merge", runs: ["r-1"], latestRun: run("completed", "open") }),
        adhoc("AH-2", { status: "failed", runs: ["r-2"] }),
        adhoc("AH-3", { status: "ready" }),
      ],
      "m1",
      ["AH-1", "AH-2", "AH-3"],
    );
    expect(screen.getByTestId("queue-chip-AH-1")).toHaveTextContent("PR open");
    await userEvent.click(screen.getByTestId("queue-chip-AH-1"));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "merge", itemId: "AH-1", runId: "r-1" });
    await userEvent.click(screen.getByTestId("queue-chip-AH-2"));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r-2", view: "failure" });
    // A row with no run has no surface to open.
    expect(within(screen.getByTestId("queue-adhoc-AH-3")).queryByRole("button", { name: "ready" })).toBeNull();
  });

  it("WQU-FR-OPQG: a row in scope_changed shows to approve, the mark scope changed, and Approve again with the plan revision of the shown answer", async () => {
    const { onReload } = renderQueue([adhoc("AH-1", { approval: "scope_changed", status: "not_approved" })], "m1", ["AH-1"]);
    const row = within(screen.getByTestId("queue-adhoc-AH-1"));
    expect(screen.getByTestId("queue-chip-AH-1")).toHaveTextContent("to approve");
    expect(row.getByText("scope changed")).toBeInTheDocument();
    await userEvent.click(row.getByRole("button", { name: "Approve again" }));
    await waitFor(() => expect(calls("approve_factory_item")).toEqual([{ itemId: "AH-1", planRevision: "rev-1" }]));
    await waitFor(() => expect(onReload).toHaveBeenCalled());
    expect(visibleToasts()[0]).toMatchObject({ level: "Info", title: "Approved again" });
  });

  it("WQU-FR-OPQG: a refused approval shows an error toast", async () => {
    approveAnswer = () => Promise.reject({ code: "stale_plan", message: "The plan changed." });
    renderQueue([adhoc("AH-1", { approval: "scope_changed", status: "not_approved" })]);
    await userEvent.click(screen.getByRole("button", { name: "Approve again" }));
    await waitFor(() => expect(visibleToasts()[0]).toMatchObject({ level: "Error", title: "Not approved" }));
  });

  it("WQU-FR-QVED: Start… offers each ready ad-hoc item, and a ready row has its own Start", async () => {
    const { onRoute } = renderQueue([adhoc("AH-1", { status: "ready" })], "m1", ["AH-1"]);
    await userEvent.click(screen.getByRole("button", { name: "Start Name of AH-1" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "batch_decision", itemId: "m1", itemIds: ["AH-1"] });
    await userEvent.click(screen.getByTestId("queue-start"));
    const last = onRoute.mock.calls[onRoute.mock.calls.length - 1][0] as { itemIds: string[] };
    expect(last.itemIds).toContain("AH-1");
  });

  it("WQU-FR-FTNV: Add… offers no ad-hoc item", () => {
    renderQueue([]);
    const add = screen.getByRole("combobox", { name: "Add…" });
    expect(within(add).getAllByRole("option").map((o) => o.textContent)).toEqual(["Add…", "Feature", "Task", "Defect"]);
  });
});
