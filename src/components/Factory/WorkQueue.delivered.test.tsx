/**
 * The features that GitHub reports as done in the work queue
 * (`WQU-work-queue.md` WQU-FR-JGTA, WQU-FR-LMUC, WQU-FR-ZVNH, WQU-FR-BQRD).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { WorkQueue } from "./WorkQueue";
import { lanesOf } from "./queueModel";
import { resetLogBufferForTest } from "../../logging";
import { resetToasts } from "../../state/toasts";
import { factoryState, item, plan, spend } from "../../test/factoryFixtures";
import type { FactoryState } from "../../types";

/** The fixture state with the feature f2 (Refunds) and its task t3 delivered outside the Factory. */
function stateWithDeliveredRefunds(): FactoryState {
  const base = factoryState();
  return {
    ...base,
    items: base.items.map((i) =>
      i.itemId === "f2"
        ? { ...i, status: "merged", deliveredOutside: true }
        : i.itemId === "t3"
          ? { ...i, status: "merged", deliveredOutside: true }
          : i,
    ),
  };
}

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});
afterEach(cleanup);

function Harness({
  initial,
  onRoute,
  onShowDelivered,
  startOn = false,
  expose,
}: {
  expose?: (set: (s: FactoryState) => void) => void;
  initial: FactoryState;
  onRoute: (r: unknown) => void;
  onShowDelivered?: (on: boolean) => void;
  startOn?: boolean;
}) {
  const [on, setOn] = useState(startOn);
  const [state, setState] = useState(initial);
  expose?.(setState);
  return (
    <WorkQueue
      state={{ data: state, error: null, loading: false, stale: false }}
      plan={{ data: plan(), error: null, loading: false, stale: false }}
      milestoneId="m1"
      milestoneName="Beta"
      spend={{ data: spend(), error: null, loading: false, stale: false }}
      keep={() => true}
      showDelivered={on}
      onShowDelivered={(next) => {
        onShowDelivered?.(next);
        setOn(next);
      }}
      onState={() => undefined}
      onReload={() => undefined}
      onRoute={onRoute as never}
    />
  );
}

const queue = () => screen.getByTestId("work-queue");

describe("WorkQueue: features delivered outside the Factory", () => {
  it("WQU-FR-JGTA: with the filter off, a done feature has no lane, no chip, and no to approve mark", () => {
    render(<Harness initial={stateWithDeliveredRefunds()} onRoute={vi.fn()} />);
    expect(screen.queryByTestId("queue-lane-f2")).not.toBeInTheDocument();
    expect(screen.queryByTestId("queue-chip-t3")).not.toBeInTheDocument();
    // The open feature of the milestone keeps its lane and its chips.
    expect(screen.getByTestId("queue-lane-f1")).toBeInTheDocument();
    expect(screen.getByTestId("queue-chip-t1")).toBeInTheDocument();
    // f2 was the only lane that read `to approve`, and it is gone.
    expect(within(queue()).queryByText("to approve")).not.toBeInTheDocument();
  });

  it("WQU-FR-JGTA: the same milestone with no done feature shows the feature lane that needs an approval", () => {
    render(<Harness initial={factoryState()} onRoute={vi.fn()} />);
    expect(screen.getByTestId("queue-lane-f2")).toBeInTheDocument();
    expect(within(screen.getByTestId("queue-lane-f2")).getByText("to approve")).toBeInTheDocument();
  });

  it("WQU-FR-LMUC: a muted line counts the done features, and it is absent where there are none", () => {
    const { unmount } = render(<Harness initial={stateWithDeliveredRefunds()} onRoute={vi.fn()} />);
    expect(screen.getByTestId("queue-delivered-note")).toHaveTextContent("1 delivered outside the Factory");
    unmount();
    render(<Harness initial={factoryState()} onRoute={vi.fn()} />);
    expect(screen.queryByTestId("queue-delivered-note")).not.toBeInTheDocument();
  });

  it("WQU-FR-LMUC: the line shows while the filter is on, too", () => {
    render(<Harness initial={stateWithDeliveredRefunds()} onRoute={vi.fn()} startOn />);
    expect(screen.getByTestId("queue-delivered-note")).toBeInTheDocument();
  });

  it("WQU-FR-ZVNH: the toggle is off at first, shows only where a feature is done, and turns the done lanes on and off", () => {
    const onShowDelivered = vi.fn();
    const { unmount } = render(
      <Harness initial={stateWithDeliveredRefunds()} onRoute={vi.fn()} onShowDelivered={onShowDelivered} />,
    );
    const toggle = screen.getByTestId("queue-delivered-toggle");
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    expect(screen.queryByTestId("queue-lane-f2")).not.toBeInTheDocument();
    fireEvent.click(toggle);
    expect(onShowDelivered).toHaveBeenLastCalledWith(true);
    expect(screen.getByTestId("queue-delivered-toggle")).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByTestId("queue-lane-f2")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("queue-delivered-toggle"));
    expect(onShowDelivered).toHaveBeenLastCalledWith(false);
    expect(screen.queryByTestId("queue-lane-f2")).not.toBeInTheDocument();
    unmount();
    render(<Harness initial={factoryState()} onRoute={vi.fn()} />);
    expect(screen.queryByTestId("queue-delivered-toggle")).not.toBeInTheDocument();
  });

  it("WQU-FR-BQRD: a shown done lane says so in words, has no chip, and cannot be moved, started, or approved", () => {
    const onRoute = vi.fn();
    render(<Harness initial={stateWithDeliveredRefunds()} onRoute={onRoute} startOn />);
    const lane = screen.getByTestId("queue-lane-f2");
    expect(within(lane).getByText("delivered outside the Factory")).toBeInTheDocument();
    expect(lane).not.toHaveAttribute("draggable");
    expect(lane).not.toHaveAttribute("tabindex");
    expect(within(lane).queryByText("to approve")).not.toBeInTheDocument();
    expect(within(lane).queryByRole("button", { name: /start/i })).not.toBeInTheDocument();
    expect(screen.queryByTestId("queue-chip-t3")).not.toBeInTheDocument();
    // Alt+ArrowUp on the lane starts no move.
    fireEvent.keyDown(lane, { key: "ArrowUp", altKey: true });
    expect(invokeMock.mock.calls.some((c) => c[0] === "preview_queue_change")).toBe(false);
    // The name opens the feature view.
    fireEvent.click(within(lane).getByRole("button", { name: "Refunds" }));
    expect(onRoute).toHaveBeenCalledWith({ kind: "plan_feature", itemId: "f2" });
  });

  it("WQU-FR-BQRD: the done lanes follow the other lanes of features", () => {
    const state = stateWithDeliveredRefunds();
    const lanes = lanesOf(state, plan(), "m1", () => true, true);
    const ids = lanes.map((l) => l.itemId);
    expect(ids.indexOf("f2")).toBeGreaterThan(ids.indexOf("f1"));
    expect(lanes.find((l) => l.itemId === "f2")?.deliveredOutside).toBe(true);
    expect(lanesOf(state, plan(), "m1", () => true, false).some((l) => l.itemId === "f2")).toBe(false);
  });

  it("WQU-FR-EHRT: a feature that GitHub marks done leaves the lanes with the next state, and one that is reopened comes back", () => {
    let set!: (s: FactoryState) => void;
    render(<Harness initial={factoryState()} onRoute={vi.fn()} expose={(s) => (set = s)} />);
    expect(screen.getByTestId("queue-lane-f2")).toBeInTheDocument();
    expect(screen.queryByTestId("queue-delivered-note")).not.toBeInTheDocument();
    act(() => set(stateWithDeliveredRefunds()));
    expect(screen.queryByTestId("queue-lane-f2")).not.toBeInTheDocument();
    expect(screen.getByTestId("queue-delivered-note")).toHaveTextContent("1 delivered outside the Factory");
    act(() => set(factoryState()));
    expect(screen.getByTestId("queue-lane-f2")).toBeInTheDocument();
    expect(screen.queryByTestId("queue-delivered-note")).not.toBeInTheDocument();
  });

  it("WQU-FR-JGTA, WQU-FR-QVED: a task of a done feature is no candidate of a batch start", () => {
    const base = stateWithDeliveredRefunds();
    // A ready issue under the done feature would be a candidate if the queue let it through.
    const state: FactoryState = {
      ...base,
      items: base.items.map((i) => (i.itemId === "t3" ? item("t3", "task", { deliveredOutside: true, status: "ready" }) : i)),
    };
    render(<Harness initial={state} onRoute={vi.fn()} startOn />);
    expect(screen.queryByTestId("queue-chip-start-t3")).not.toBeInTheDocument();
  });
});
