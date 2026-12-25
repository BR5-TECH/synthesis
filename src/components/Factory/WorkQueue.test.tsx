/**
 * The work queue (`WQU-work-queue.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { WorkQueue, ORDER_NOTE } from "./WorkQueue";
import { STALE_NOTICE } from "./QueueMove";
import { resetLogBufferForTest } from "../../logging";
import { batchDecisionRequest, resetBatchDecisionForTest } from "../../state/batchDecision";
import { resetToasts, visibleToasts } from "../../state/toasts";
import { factoryState, plan, spend } from "../../test/factoryFixtures";
import type { FactoryState, QueuePreview } from "../../types";

let handlers: Record<string, (args: Record<string, unknown>) => unknown>;

const calls = (cmd: string) =>
  invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

const PREVIEW: QueuePreview = {
  order: ["t2", "t1", "x1"],
  overlaps: [{ items: ["t1", "t2"], paths: ["src/x.ts"] }],
  addedOverlaps: [{ items: ["t1", "t2"], paths: ["src/x.ts"] }],
  removedOverlaps: [],
  approvalsReset: [],
};

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  resetBatchDecisionForTest();
  handlers = { preview_queue_change: () => PREVIEW };
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (handlers[cmd]) return Promise.resolve().then(() => handlers[cmd](args));
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});
afterEach(cleanup);

/** A queue whose state the test can replace, as a refresh does. */
function Harness({
  initial,
  milestoneId,
  onRoute,
  onReload,
  expose,
}: {
  initial: FactoryState;
  milestoneId: string | null;
  onRoute: (r: unknown) => void;
  onReload: () => void;
  expose: (set: (s: FactoryState) => void) => void;
}) {
  const [state, setState] = useState(initial);
  expose(setState);
  return (
    <WorkQueue
      state={{ data: state, error: null, loading: false, stale: false }}
      plan={{ data: plan(), error: null, loading: false, stale: false }}
      milestoneId={milestoneId}
      milestoneName={milestoneId === "m1" ? "Beta" : milestoneId}
      spend={{ data: spend({ limit: { money: 120, tokens: null } }), error: null, loading: false, stale: false }}
      keep={() => true}
      showDelivered={false}
      onShowDelivered={() => undefined}
      onState={setState}
      onReload={onReload}
      onRoute={onRoute as never}
    />
  );
}

function renderQueue(initial: FactoryState = factoryState(), milestoneId: string | null = "m1") {
  const onRoute = vi.fn();
  const onReload = vi.fn();
  let set!: (s: FactoryState) => void;
  render(
    <Harness initial={initial} milestoneId={milestoneId} onRoute={onRoute} onReload={onReload} expose={(s) => (set = s)} />,
  );
  return { onRoute, onReload, setState: (s: FactoryState) => set(s) };
}

const queue = () => screen.getByTestId("work-queue");

describe("WorkQueue: lanes", () => {
  it("WQU-FR-PEJC, WQU-FR-SVRZ: the header names the milestone and its spend; the note stands under the lanes", () => {
    renderQueue();
    expect(within(queue()).getByText("Work queue")).toBeInTheDocument();
    expect(within(queue()).getByText("Beta")).toBeInTheDocument();
    expect(screen.getByTestId("queue-spend")).toHaveTextContent("$41.20 / $120.00");
    expect(within(queue()).getByText(ORDER_NOTE)).toBeInTheDocument();
  });

  it("WQU-FR-MKVU, WQU-FR-AOPS, WQU-FR-LWBU, WQU-FR-TNAY: lanes with IDs, names, chips, and marks", () => {
    renderQueue();
    const f1 = screen.getByTestId("queue-lane-f1");
    expect(within(f1).getByText("FA-1")).toBeInTheDocument();
    expect(within(f1).getByText("Card capture")).toBeInTheDocument();
    expect(screen.getByTestId("queue-chip-t1")).toHaveTextContent("T1 no PR");
    expect(screen.getByTestId("queue-chip-t1")).toHaveAttribute("data-tone", "accent");
    expect(screen.getByTestId("queue-chip-t2")).toHaveTextContent("T2 waits T1");
    expect(within(screen.getByTestId("queue-lane-f2")).getByRole("button", { name: "to approve" })).toBeInTheDocument();
    const x1 = screen.getByTestId("queue-lane-x1");
    expect(within(x1).getByText("defect")).toBeInTheDocument();
    expect(within(x1).getByText("off-HLD")).toBeInTheDocument();
    expect(screen.getByTestId("queue-chip-x1")).toHaveAttribute("data-tone", "danger");
  });

  it("WQU-FR-TNAY: a lane in scope_changed shows the mark", () => {
    const state = factoryState();
    state.items = state.items.map((i) => (i.itemId === "f1" ? { ...i, approval: "scope_changed" } : i));
    renderQueue(state);
    expect(within(screen.getByTestId("queue-lane-f1")).getByText("scope changed")).toBeInTheDocument();
  });

  it("WQU-FR-PEJC: with no milestone, the queue says so", () => {
    renderQueue(factoryState(), null);
    expect(queue()).toHaveTextContent("No milestone is selected.");
  });

  it("WQU-FR-KKBS: a chip opens the surface of its status", async () => {
    const { onRoute } = renderQueue();
    await userEvent.click(screen.getByTestId("queue-chip-x1"));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "run", runId: "r-x1", view: "failure" });
    await userEvent.click(screen.getByTestId("queue-chip-t1"));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "merge", itemId: "t1", runId: "r-t1" });
  });

  it("WQU-FR-PBWO, WQU-FR-HFMJ: Graph opens the Map and Lanes stays; Add opens the add flow of the Map with the chosen kind", async () => {
    const { onRoute } = renderQueue();
    const view = within(queue()).getByRole("radiogroup", { name: "Queue view" });
    await userEvent.click(within(view).getByRole("radio", { name: "Graph" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "plan_item", itemId: "m1" });
    expect(within(view).getByRole("radio", { name: "Lanes" })).toHaveAttribute("aria-checked", "true");
    const add = screen.getByRole("combobox", { name: "Add…" });
    await userEvent.selectOptions(add, "task");
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "plan_add", milestoneId: "m1", itemKind: "task" });
    expect(add).toHaveValue("");
    await userEvent.selectOptions(add, "defect");
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "plan_add", milestoneId: "m1", itemKind: "defect" });
    expect(onRoute).toHaveBeenCalledTimes(3);
  });

  it("WQU-FR-AOPS: a running chip shows pass N in the work phase of its latest run, and review in its review or proof phase", () => {
    const base = factoryState();
    const run = (phase: "work" | "review" | "proof", pass: number) => ({
      runId: "r",
      state: "running",
      pass,
      phase,
      proof: null,
    });
    const state = factoryState({
      items: base.items.map((i) => {
        if (i.itemId === "t1") return { ...i, status: "running" as const, latestRun: run("work", 2) };
        if (i.itemId === "t2") return { ...i, status: "running" as const, waitsOn: [], latestRun: run("review", 1) };
        if (i.itemId === "x1") return { ...i, status: "running" as const, latestRun: run("proof", 3) };
        return i;
      }),
    });
    renderQueue(state);
    expect(screen.getByTestId("queue-chip-t1")).toHaveTextContent("T1 pass 2");
    expect(screen.getByTestId("queue-chip-t1")).not.toHaveAttribute("data-tone");
    expect(screen.getByTestId("queue-chip-t2")).toHaveTextContent("T2 review");
    expect(screen.getByTestId("queue-chip-x1")).toHaveTextContent("review");
  });

  it("WQU-FR-AOPS, FOR-FR-YIZH: a run that makes its proof (state proving, phase proof) shows review, in no danger tone", () => {
    const base = factoryState();
    const state = factoryState({
      items: base.items.map((i) =>
        i.itemId === "t1"
          ? { ...i, status: "running" as const, latestRun: { runId: "r-t1", state: "proving", pass: 2, phase: "proof" as const, proof: null } }
          : i,
      ),
    });
    renderQueue(state);
    const chip = screen.getByTestId("queue-chip-t1");
    expect(chip).toHaveTextContent("T1 review");
    expect(chip).not.toHaveTextContent("pass");
    expect(chip).not.toHaveAttribute("data-tone", "danger");
  });

  it("WQU-FR-MKVU, WQU-FR-MSPQ, RMP-FR-VHAE: each lane is a named group, and the name of a feature lane opens its full feature view", async () => {
    const { onRoute } = renderQueue();
    const f1 = screen.getByTestId("queue-lane-f1");
    expect(f1).toHaveAttribute("role", "group");
    expect(f1).toHaveAccessibleName("Card capture");
    await userEvent.click(within(f1).getByRole("button", { name: "Card capture" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "plan_feature", itemId: "f1" });
    // A defect lane has no feature view: its name is plain text.
    expect(within(screen.getByTestId("queue-lane-x1")).queryByRole("button", { name: "Decline text" })).toBeNull();
  });

  it("WQU-FR-SHRU: the milestone autonomy menu sets the milestone scope, and Project level removes it", async () => {
    handlers.set_factory_autonomy = (args) => {
      const level = args.level as "batch" | null;
      return factoryState({ autonomy: { project: "step", items: level ? [{ itemId: "m1", level }] : [] } });
    };
    renderQueue();
    const menu = screen.getByRole("combobox", { name: "Autonomy for this milestone" });
    await userEvent.selectOptions(menu, "batch");
    expect(calls("set_factory_autonomy")[0]).toEqual({ scope: { kind: "item", itemId: "m1" }, level: "batch" });
    expect(await within(queue()).findByText("Batch", { selector: ".fac-queue__level" })).toBeInTheDocument();
    await userEvent.selectOptions(menu, "project");
    expect(calls("set_factory_autonomy")[1]).toEqual({ scope: { kind: "item", itemId: "m1" }, level: null });
    await waitFor(() => expect(queue().querySelector(".fac-queue__level")).toBeNull());
  });

  it("WQU-FR-SHRU: a refused level shows an error toast", async () => {
    handlers.set_factory_autonomy = () => Promise.reject({ code: "no_project_open", message: "No project is open." });
    renderQueue();
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Autonomy for this milestone" }), "batch");
    await waitFor(() => expect(visibleToasts()[0]).toMatchObject({ level: "Error" }));
  });
});

describe("WorkQueue: moves", () => {
  it("WQU-FR-XQVZ, WQU-FR-EVWW: Alt+↑ previews a higher priority, shows the new order and the overlap, and writes nothing", async () => {
    renderQueue();
    fireEvent.keyDown(screen.getByTestId("queue-lane-f1"), { key: "ArrowUp" });
    expect(calls("preview_queue_change")).toHaveLength(0);
    fireEvent.keyDown(screen.getByTestId("queue-chip-t1"), { key: "ArrowUp", altKey: true });
    expect(calls("preview_queue_change")[0]).toEqual({
      change: [{ kind: "set_priority", itemId: "t1", priority: "high" }],
    });
    const preview = await screen.findByTestId("queue-preview");
    expect(await within(preview).findByText("moved ▸ Tokenize")).toBeInTheDocument();
    expect(within(preview).getByText("New overlap: Tokenize and Card form share src/x.ts")).toBeInTheDocument();
    expect(calls("apply_queue_change")).toHaveLength(0);
  });

  it("WQU-FR-XQVZ: Alt+↓ on a focused lane previews a lower priority for its feature", async () => {
    renderQueue();
    fireEvent.keyDown(screen.getByTestId("queue-lane-f1"), { key: "ArrowDown", altKey: true });
    expect(calls("preview_queue_change")).toEqual([{ change: [{ kind: "set_priority", itemId: "f1", priority: "low" }] }]);
    const preview = await screen.findByTestId("queue-preview");
    expect(within(preview).getByRole("button", { name: "Confirm" })).toBeInTheDocument();
  });

  it("WQU-FR-XQVZ: Alt+↑ at the high priority previews nothing", () => {
    renderQueue();
    // t2 has the priority high in the plan.
    fireEvent.keyDown(screen.getByTestId("queue-chip-t2"), { key: "ArrowUp", altKey: true });
    expect(calls("preview_queue_change")).toHaveLength(0);
  });

  it("WQU-FR-XQVZ: a drop on another item proposes a dependency edge from that item", async () => {
    renderQueue();
    const transfer = { setData: vi.fn(), effectAllowed: "" };
    fireEvent.dragStart(screen.getByTestId("queue-chip-t2"), { dataTransfer: transfer });
    fireEvent.drop(screen.getByTestId("queue-lane-x1"), { dataTransfer: transfer });
    expect(calls("preview_queue_change")[0]).toEqual({ change: [{ kind: "add_edge", from: "x1", to: "t2" }] });
    fireEvent.dragStart(screen.getByTestId("queue-chip-t1"), { dataTransfer: transfer });
    fireEvent.drop(screen.getByTestId("queue-chip-t1"), { dataTransfer: transfer });
    expect(calls("preview_queue_change")).toHaveLength(1);
  });

  it("WQU-FR-UHFJ: Confirm applies the change with the plan revision of the shown answer", async () => {
    handlers.apply_queue_change = () => factoryState({ planRevision: "rev-2" });
    renderQueue();
    fireEvent.keyDown(screen.getByTestId("queue-chip-t1"), { key: "ArrowUp", altKey: true });
    const confirm = await within(await screen.findByTestId("queue-preview")).findByRole("button", { name: "Confirm" });
    await waitFor(() => expect(confirm).toBeEnabled());
    await userEvent.click(confirm);
    expect(calls("apply_queue_change")[0]).toEqual({
      change: [{ kind: "set_priority", itemId: "t1", priority: "high" }],
      planRevision: "rev-1",
    });
    await waitFor(() => expect(screen.queryByTestId("queue-preview")).toBeNull());
    expect(visibleToasts()[0]).toMatchObject({ level: "Info", title: "Queue changed" });
    expect(screen.queryByTestId("queue-notice")).toBeNull();
  });

  it("WQU-FR-UHFJ, FRG-FR-QOFK: after Confirm the queue shows the returned state, and the next move uses its revision", async () => {
    const base = factoryState();
    handlers.apply_queue_change = () =>
      factoryState({
        planRevision: "rev-2",
        items: base.items.map((i) => (i.itemId === "t2" ? { ...i, status: "ready" as const, waitsOn: [] } : i)),
      });
    renderQueue();
    fireEvent.keyDown(screen.getByTestId("queue-chip-t1"), { key: "ArrowUp", altKey: true });
    const confirm = await within(await screen.findByTestId("queue-preview")).findByRole("button", { name: "Confirm" });
    await waitFor(() => expect(confirm).toBeEnabled());
    await userEvent.click(confirm);
    await waitFor(() => expect(screen.getByTestId("queue-chip-t2")).toHaveTextContent("T2 ready"));
    expect(screen.queryByTestId("queue-notice")).toBeNull();

    fireEvent.keyDown(screen.getByTestId("queue-lane-f1"), { key: "ArrowDown", altKey: true });
    const again = await within(await screen.findByTestId("queue-preview")).findByRole("button", { name: "Confirm" });
    await waitFor(() => expect(again).toBeEnabled());
    await userEvent.click(again);
    await waitFor(() => expect(calls("apply_queue_change")).toHaveLength(2));
    expect(calls("apply_queue_change")[1]).toMatchObject({ planRevision: "rev-2" });
  });

  it("WQU-FR-UHFJ: Cancel and Escape restore the order and write nothing", async () => {
    renderQueue();
    const laneOrder = () => [...queue().querySelectorAll("[data-testid^='queue-lane-']")].map((l) => l.getAttribute("data-testid"));
    const chipOrder = () => [...queue().querySelectorAll("[data-testid^='queue-chip-']")].map((c) => c.getAttribute("data-testid"));
    const lanesBefore = laneOrder();
    const chipsBefore = chipOrder();
    expect(lanesBefore).toEqual(["queue-lane-f1", "queue-lane-f2", "queue-lane-x1", "queue-lane-x2"]);
    fireEvent.keyDown(screen.getByTestId("queue-chip-t1"), { key: "ArrowUp", altKey: true });
    await userEvent.click(await within(await screen.findByTestId("queue-preview")).findByRole("button", { name: "Cancel" }));
    expect(screen.queryByTestId("queue-preview")).toBeNull();
    fireEvent.keyDown(screen.getByTestId("queue-chip-t1"), { key: "ArrowUp", altKey: true });
    await screen.findByTestId("queue-preview");
    fireEvent.keyDown(queue(), { key: "Escape" });
    expect(screen.queryByTestId("queue-preview")).toBeNull();
    expect(calls("apply_queue_change")).toHaveLength(0);
    expect(laneOrder()).toEqual(lanesBefore);
    expect(chipOrder()).toEqual(chipsBefore);
    expect(queue().querySelector("[data-moved='true']")).toBeNull();
  });

  it("WQU-FR-UDUT: a stale plan reloads and shows the notice", async () => {
    handlers.apply_queue_change = () => Promise.reject({ code: "stale_plan", message: "The plan changed." });
    const { onReload } = renderQueue();
    fireEvent.keyDown(screen.getByTestId("queue-chip-t1"), { key: "ArrowUp", altKey: true });
    const confirm = await within(await screen.findByTestId("queue-preview")).findByRole("button", { name: "Confirm" });
    await waitFor(() => expect(confirm).toBeEnabled());
    await userEvent.click(confirm);
    expect(await screen.findByTestId("queue-notice")).toHaveTextContent(STALE_NOTICE);
    expect(screen.queryByTestId("queue-preview")).toBeNull();
    expect(onReload).toHaveBeenCalled();
  });

  it("WQU-FR-UDUT: another refusal shows its text inline and keeps the preview", async () => {
    handlers.apply_queue_change = () => Promise.reject({ code: "flow_invalid", message: "The plan would hold a cycle." });
    renderQueue();
    fireEvent.keyDown(screen.getByTestId("queue-chip-t1"), { key: "ArrowUp", altKey: true });
    const preview = await screen.findByTestId("queue-preview");
    const confirm = await within(preview).findByRole("button", { name: "Confirm" });
    await waitFor(() => expect(confirm).toBeEnabled());
    await userEvent.click(confirm);
    expect(await within(preview).findByRole("alert")).toHaveTextContent("The plan would hold a cycle.");
  });

  it("WQU-FR-EVWW: a refused preview shows its error and Confirm stays disabled", async () => {
    handlers.preview_queue_change = () => Promise.reject({ code: "flow_invalid", message: "Not valid." });
    renderQueue();
    fireEvent.keyDown(screen.getByTestId("queue-chip-t1"), { key: "ArrowUp", altKey: true });
    const preview = await screen.findByTestId("queue-preview");
    expect(await within(preview).findByRole("alert")).toHaveTextContent("Not valid.");
    expect(within(preview).getByRole("button", { name: "Confirm" })).toBeDisabled();
  });

  it("WQU-FR-LGEC: a refresh while the preview is open closes it and shows the stale notice", async () => {
    const { setState } = renderQueue();
    fireEvent.keyDown(screen.getByTestId("queue-chip-t1"), { key: "ArrowUp", altKey: true });
    await within(await screen.findByTestId("queue-preview")).findByText("moved ▸ Tokenize");
    setState(factoryState({ planRevision: "rev-9" }));
    expect(await screen.findByTestId("queue-notice")).toHaveTextContent(STALE_NOTICE);
    expect(screen.queryByTestId("queue-preview")).toBeNull();
  });
});

describe("WorkQueue: start", () => {
  const ready = () => {
    const base = factoryState();
    return factoryState({
      items: base.items.map((i) => (i.itemId === "t2" || i.itemId === "x1" ? { ...i, status: "ready" as const, waitsOn: [] } : i)),
    });
  };

  it("WQU-FR-QVED, BTD-FR-ZBAB: Go… opens the Go window on the milestone, a lane on its feature, and Start on one item", async () => {
    const { onRoute } = renderQueue(ready());
    await userEvent.click(screen.getByTestId("queue-go"));
    expect(batchDecisionRequest()?.go).toEqual({ scope: { kind: "milestone", itemId: "m1" }, name: "Beta" });
    await userEvent.click(screen.getByTestId("queue-go-f1"));
    expect(batchDecisionRequest()?.go?.scope).toEqual({ kind: "feature", itemId: "f1" });
    await userEvent.click(screen.getByTestId("queue-go-x1"));
    expect(batchDecisionRequest()?.go?.scope).toEqual({ kind: "items", itemIds: ["x1"] });
    await userEvent.click(screen.getByRole("button", { name: "Start Card form" }));
    expect(onRoute).toHaveBeenLastCalledWith({ kind: "batch_decision", itemId: "m1", itemIds: ["t2"] });
    // A chip that is not ready has no Start.
    expect(screen.queryByTestId("queue-chip-start-t1")).toBeNull();
  });

  it("WQU-FR-AOPS, WQU-FR-QVED: an item that waits for a slot says so and offers no Start", () => {
    const state = factoryState();
    Object.assign(state.items.find((i) => i.itemId === "t2")!, { status: "ready", waitsOn: [], waitsForSlot: true });
    renderQueue(state);
    expect(screen.getByTestId("queue-chip-t2")).toHaveTextContent("waits for a slot");
    expect(screen.queryByTestId("queue-chip-start-t2")).not.toBeInTheDocument();
  });

  it("WQU-FR-UOQY, WQU-FR-AOPS: a hold by the Maintainer names what it waits for, and Release ends it", async () => {
    const state = factoryState();
    const t2 = state.items.find((i) => i.itemId === "t2")!;
    Object.assign(t2, { status: "held", heldBy: "maintainer", heldFor: ["t1"] });
    handlers.release_factory_hold = () => {
      const next = factoryState();
      Object.assign(next.items.find((i) => i.itemId === "t2")!, { status: "ready", waitsOn: [] });
      return next;
    };
    renderQueue(state);
    const chip = screen.getByTestId("queue-chip-t2");
    expect(chip).toHaveTextContent("held by Maintainer");
    expect(chip.title).toMatch(/held until .+ merges/);
    await userEvent.click(screen.getByTestId("queue-release-t2"));
    await waitFor(() => expect(screen.getByTestId("queue-chip-t2")).toHaveTextContent("ready"));
    expect(calls("release_factory_hold")).toEqual([{ itemId: "t2" }]);
    expect(screen.getByTestId("queue-chip-t2")).toHaveFocus();
  });

  it("WQU-FR-SHRU: the menu of a lane sets the level of its feature, and shows it", async () => {
    handlers.set_factory_autonomy = () =>
      factoryState({ autonomy: { project: "step", items: [{ itemId: "f1", level: "next_gate" }] } });
    renderQueue();
    await userEvent.click(screen.getByRole("button", { name: "Actions of Card capture" }));
    expect(screen.getByRole("menuitem", { name: "✓ Milestone level" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Run to next gate" }));
    expect(calls("set_factory_autonomy")).toEqual([{ scope: { kind: "item", itemId: "f1" }, level: "next_gate" }]);
    await waitFor(() => expect(screen.getByTestId("queue-lane-f1")).toHaveTextContent("Run to next gate"));
  });

  it("WQU-FR-SHRU: the menu of a chip sets the level of one task, under the one of its feature", async () => {
    handlers.set_factory_autonomy = () => factoryState();
    renderQueue();
    fireEvent.contextMenu(screen.getByTestId("queue-chip-t2"));
    expect(screen.getByRole("menuitem", { name: /Feature level/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Step by step" }));
    expect(calls("set_factory_autonomy")).toEqual([{ scope: { kind: "item", itemId: "t2" }, level: "step" }]);
  });

  it("WQU-FR-NRBJ, FMR-FR-FJRP: the menu of a feature sets and removes its own merge rule, also while its work runs", async () => {
    const own = factoryState({ mergeRule: { project: "ask", features: [{ itemId: "f1", rule: "when_green" }] } });
    handlers.set_factory_merge_rule = () => factoryState();
    renderQueue(own);
    await userEvent.click(screen.getByRole("button", { name: "Actions of Card capture" }));
    expect(screen.getByRole("menuitem", { name: "✓ Merge: when green" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Merge: project rule" }));
    expect(calls("set_factory_merge_rule")).toEqual([{ scope: { kind: "item", itemId: "f1" }, rule: null }]);
  });

  it("WQU-FR-PZSF, WQU-FR-MMNV: shelved work leaves the lanes for a closed group, which gives it back", async () => {
    const entry = { target: { kind: "item" as const, itemId: "f1" }, note: "After the audit", until: "2027-02-01", at: "2026-12-01T00:00:00Z" };
    const base = factoryState();
    handlers.set_factory_shelf = () => factoryState();
    renderQueue(
      factoryState({
        shelf: [entry, { ...entry, target: { kind: "hld_feature" as const, featureId: "FA-9" } }],
        items: base.items.map((i) => (["f1", "t1", "t2"].includes(i.itemId) ? { ...i, status: "shelved" as const } : i)),
      }),
    );
    expect(screen.queryByTestId("queue-lane-f1")).toBeNull();
    const group = screen.getByTestId("queue-shelf");
    expect(group).not.toHaveAttribute("open");
    expect(group).toHaveTextContent("On the shelf · 1");
    expect(within(group).getByText("After the audit")).toBeInTheDocument();
    // The date has a place of its own, so a long note never hides it.
    expect(within(group).getByText("look again on 2027-02-01")).toBeInTheDocument();
    await userEvent.click(within(group).getByRole("button", { name: "Take off the shelf" }));
    expect(calls("set_factory_shelf")).toEqual([{ target: entry.target, entry: null }]);
    expect(await screen.findByTestId("queue-lane-f1")).toBeInTheDocument();
  });

  it("WQU-FR-LVUN, WQU-FR-LFBP: a chip waits for another project only where the plan is on GitHub", async () => {
    renderQueue();
    fireEvent.contextMenu(screen.getByTestId("queue-chip-t1"));
    const entry = screen.getByRole("menuitem", { name: "Waits for another project…" });
    expect(entry).toHaveAttribute("title", "The plan must be a GitHub Project");
    await userEvent.click(entry);
    expect(screen.queryByRole("dialog")).toBeNull();
    cleanup();
    handlers.get_delivery_source = () => ({ kind: "github" });
    handlers.get_factory_state = () => factoryState({ planRevision: "rev-7" });
    handlers.apply_queue_change = () => factoryState();
    renderQueue();
    fireEvent.contextMenu(screen.getByTestId("queue-chip-t1"));
    await waitFor(() => expect(screen.getByRole("menuitem", { name: "Waits for another project…" })).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Waits for another project…" }));
    await userEvent.type(screen.getByLabelText("Address of the issue"), "https://github.com/acme/api/issues/9");
    await userEvent.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(calls("apply_queue_change")).toEqual([
      { change: [{ kind: "add_external_blocker", itemId: "t1", url: "https://github.com/acme/api/issues/9" }], planRevision: "rev-7" },
    ]);
  });
});
