import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { RemoteIndicator } from "./remoteIndicator";
import { computeMachine } from "../../test/computeFixtures";
import { resetLogBufferForTest } from "../../logging";
import { makeRun } from "../../test/graduationFixtures";
import type { RemoteRunView } from "../../types/compute";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const remote: RemoteRunView = {
  target: "remote_vm",
  providerLabel: "Cloud",
  phase: "preparing",
  detail: "Shipping the image: 340 MB sent",
  machineId: "vm-1",
};

afterEach(cleanup);

let destroying: Promise<void>;
let release: () => void;

beforeEach(() => {
  resetLogBufferForTest();
  destroying = new Promise((resolve) => {
    release = resolve;
  });
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string) => {
    if (command === "append_log_records") return Promise.resolve();
    if (command === "list_compute_machines") {
      return Promise.resolve([
        computeMachine({
          state: "running_turn",
          loses: "turn",
          createdAtMs: Date.now() - 61 * 60_000,
          hourly: 0.25,
          expiresAtMs: Date.now() + 3 * 3_600_000,
        }),
      ]);
    }
    if (command === "destroy_compute_machine") return destroying;
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
});

describe("the remote indicator of a run", () => {
  it("RXU-FR-INDI, RXU-FR-PHAS, RXU-FR-COST, RXU-FR-WETN: names the target, the phase and the cost of the VM", async () => {
    render(<RemoteIndicator run={{ ...makeRun("r1", "working"), remote }} />);

    expect(screen.getByRole("region", { name: "Remote execution" })).toHaveTextContent(
      "Remote with a provisioned VM · Cloud",
    );
    expect(screen.getByTestId("graduation-remote-phase")).toHaveTextContent(
      "Preparing the machine",
    );
    expect(screen.getByText(/go to a machine that is not this computer/)).toBeVisible();
    expect(screen.getByText(remote.detail)).toBeVisible();
    expect(await screen.findByTestId("graduation-remote-cost")).toHaveTextContent(
      /Running a turn\. EUR 0\.25\/h, EUR 0\.50 so far, ends in (3 h 0 min|2 h 59 min) \(maximum lifetime\)/,
    );
  });

  it("RXU-FR-WXGU, RXU-FR-HSBT: the destroy button says what is lost before it destroys the VM", async () => {
    const user = userEvent.setup();
    render(<RemoteIndicator run={{ ...makeRun("r1", "working"), remote }} />);
    const destroyed = () =>
      invokeMock.mock.calls.filter(([name]) => name === "destroy_compute_machine");

    await user.click(await screen.findByRole("button", { name: "Destroy vm-1" }));
    expect(screen.getByText("A turn runs on this VM. Its work is lost.")).toBeVisible();
    expect(destroyed()).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Confirm destroy vm-1" }));
    // The button waits for the vendor and does not act again.
    await user.click(await screen.findByRole("button", { name: "Destroying vm-1" }));
    release();
    expect(await screen.findByRole("button", { name: "Destroy vm-1" })).toBeVisible();
    expect(destroyed()).toEqual([["destroy_compute_machine", { id: "vm-1" }]]);
  });

  it("RXU-FR-PHAS: a run that runs no turn shows no live phase, and a local run shows nothing", () => {
    const resting = { ...makeRun("r1", "completed"), remote };
    const { rerender, container } = render(<RemoteIndicator run={resting} />);
    expect(screen.getByTestId("graduation-remote-phase")).toHaveTextContent("Not running a turn");
    expect(screen.queryByText(remote.detail)).not.toBeInTheDocument();

    const left = "The edits of this turn are still on the machine.";
    rerender(<RemoteIndicator run={{ ...resting, remote: { ...remote, phase: "idle", detail: left } }} />);
    expect(screen.getByText(left)).toBeVisible();

    rerender(<RemoteIndicator run={makeRun("r2", "working")} />);
    expect(container).toBeEmptyDOMElement();
  });
});
