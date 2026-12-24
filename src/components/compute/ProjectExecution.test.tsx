import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { ProjectExecution } from "./ProjectExecution";
import {
  computeKinds,
  executorPoolState,
  executorView,
  hetznerProvider,
  sshExecutor,
} from "../../test/computeFixtures";
import { setWindowProjectId } from "../../api/invoke";
import { resetLogBufferForTest } from "../../logging";
import { resetEnvironmentsForTest } from "../../state/environments";
import type { ExecutorPool, ExecutorPoolState } from "../../types/compute";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

let state: ExecutorPoolState;
let refusal: string | null;
const saved = () =>
  invokeMock.mock.calls
    .filter(([name]) => name === "save_executor_pool")
    .map(([, args]) => (args as { pool: ExecutorPool }).pool);

/** What the backend answers after a save: the executors in the new order. */
function stored(pool: ExecutorPool): ExecutorPoolState {
  const known = [...state.executors, sshExecutor()];
  const executors = pool.executors.map(
    (member) => known.find((e) => e.providerId === (member.providerId ?? null)) ?? executorView(),
  );
  return { ...executorPoolState(executors), pool };
}

afterEach(() => {
  cleanup();
  setWindowProjectId(null);
  resetEnvironmentsForTest();
});

beforeEach(() => {
  resetLogBufferForTest();
  state = executorPoolState();
  refusal = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string, args?: { pool: ExecutorPool }) => {
    switch (command) {
      case "list_environments":
        return Promise.resolve([{ id: "b01d", name: "Build box" }]);
      case "append_log_records":
      case "open_settings_window":
        return Promise.resolve();
      case "load_machine_size":
        return Promise.resolve(null);
      case "list_compute_kinds":
        return Promise.resolve(computeKinds());
      case "load_executor_pool":
        return Promise.resolve(state);
      case "save_executor_pool":
        return refusal ? Promise.reject(new Error(refusal)) : Promise.resolve(stored(args!.pool));
      default:
        return Promise.reject(new Error(`unexpected command ${command}`));
    }
  });
});

const row = (name: string) => screen.findByRole("listitem", { name });

describe("Project settings, Execution", () => {
  it("RXU-FR-TRGT, RXU-FR-LEAV, RXU-FR-NOIS, RXU-FR-SLEP: a provider in the pool states what leaves and what a closed laptop does", async () => {
    const user = userEvent.setup();
    render(<ProjectExecution />);
    await row("This machine");
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText("Add an executor"), "cp-ssh");
    await user.click(screen.getByRole("button", { name: "Add" }));

    const note = await screen.findByRole("note");
    for (const part of [/source code/, /prompts/, /credential of the agent/]) {
      expect(note).toHaveTextContent(part);
    }
    expect(screen.getByText(/Microsandbox and the local isolation settings/)).toBeVisible();
    expect(screen.getByText(/finishes there\. The next step of the run waits/)).toBeVisible();
    await user.click(screen.getByRole("radio", { name: /^Build/ }));
    const executors = [{ providerId: null }, { providerId: "cp-ssh" }];
    await waitFor(() =>
      expect(saved()).toEqual([
        { executors, imageDelivery: "auto" },
        { executors, imageDelivery: "build" },
      ]),
    );
    // A host that the author has fixes its size.
    expect(screen.queryByRole("radiogroup", { name: /^VM size/ })).not.toBeInTheDocument();
  });

  it("RXU-FR-BACP: each executor that makes virtual machines has its own size", async () => {
    const cloud = { providerId: "cp-hz", label: "Cloud", kind: "vm_provider" as const };
    state = executorPoolState([executorView(), executorView(cloud)], {
      vmProviders: [hetznerProvider(), hetznerProvider({ id: "cp-2", label: "Second cloud" })],
    });
    render(<ProjectExecution />);
    for (const name of ["Cloud", "Second cloud"]) {
      const group = { name: `VM size of ${name} for this project` };
      const sizes = await screen.findByRole("radiogroup", group);
      expect(within(sizes).getByRole("radio", { name: /size of the provider/ })).toBeChecked();
    }
  });

  it("RXU-FR-SLEP, RNU-FR-WHCH: in an environment the runs continue, and its host is named", async () => {
    setWindowProjectId("remote://b01d/home/me/acme");
    state = executorPoolState([executorView(), sshExecutor()]);
    render(<ProjectExecution />);
    expect(await screen.findByText(/the runs continue\. Build box directs them/)).toBeVisible();
    expect(screen.getByText("What leaves Build box")).toBeVisible();
    expect(screen.queryByText(/this computer sleeps/)).not.toBeInTheDocument();
  });

  it("RXU-FR-PLST, RXU-FR-ORDR: each executor shows its use and its state, and the author changes the order", async () => {
    const user = userEvent.setup();
    const message = "No SSH connection to build.example.com:22.";
    state = executorPoolState([
      executorView({ maxRuns: 2, inUse: 1 }),
      sshExecutor({ inUse: 1, state: "no_answer", message }),
    ]);
    render(<ProjectExecution />);

    expect(await row("This machine")).toHaveTextContent(/1 of 2 runs.*Ready/);
    const host = await row("Build server");
    expect(host).toHaveTextContent(/1 run.*Does not answer/);
    expect(host).toHaveTextContent(message);
    expect(screen.getByText(/first executor in this list that has room/)).toBeVisible();

    await user.click(within(host).getByRole("button", { name: "Move Build server down" }));
    expect(saved()).toEqual([]);
    await user.click(within(host).getByRole("button", { name: "Move Build server up" }));

    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent("Build server is number 1 of 2."),
    );
    expect(saved()[0].executors).toEqual([{ providerId: "cp-ssh" }, { providerId: null }]);
    expect(screen.getByRole("button", { name: "Move Build server up" })).toHaveFocus();
  });

  it("RXU-FR-LAST: the last executor cannot be removed, and another one can", async () => {
    const user = userEvent.setup();
    state = executorPoolState([executorView(), sshExecutor()]);
    render(<ProjectExecution />);

    await user.click(await screen.findByRole("button", { name: "Remove This machine" }));

    const last = await screen.findByRole("button", { name: "Remove Build server" });
    await waitFor(() => expect(last).toHaveAccessibleDescription(/needs one executor/));
    await user.click(last);
    expect(saved()).toEqual([
      { executors: [{ providerId: "cp-ssh" }], imageDelivery: "auto" },
    ]);
  });

  it("RXU-FR-TRGT: the limit of this machine is saved when the author leaves the field", async () => {
    const user = userEvent.setup();
    render(<ProjectExecution />);

    await user.type(await screen.findByLabelText("Runs at one time"), "12");
    expect(saved()).toEqual([]);
    await user.tab();

    await waitFor(() => expect(saved()).toHaveLength(1));
    expect(saved()[0].executors).toEqual([{ providerId: null, maxRuns: 12 }]);
  });

  it("RXU-FR-TRGT: two changes that follow each other are both stored", async () => {
    const user = userEvent.setup();
    state = executorPoolState([executorView(), sshExecutor()]);
    render(<ProjectExecution />);

    await user.type(await screen.findByLabelText("Runs at one time"), "3");
    // The click takes the focus from the field, so the limit is saved first.
    await user.click(screen.getByRole("button", { name: "Move This machine down" }));

    await waitFor(() => expect(saved()).toHaveLength(2));
    expect(saved()[1].executors).toEqual([
      { providerId: "cp-ssh" },
      { providerId: null, maxRuns: 3 },
    ]);
  });

  it("RXU-FR-REFU: a refused save shows its correction and keeps the pool", async () => {
    const user = userEvent.setup();
    refusal = "codex_login_folder: Codex in login folder mode cannot run on another machine.";
    render(<ProjectExecution />);

    await user.click(await screen.findByRole("button", { name: "Add" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Codex in login folder mode cannot run on another machine.",
    );
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
  });

  it("RXU-FR-RYVS: with no other provider, the section opens the Compute settings", async () => {
    const user = userEvent.setup();
    state = executorPoolState([executorView()], { available: [] });
    render(<ProjectExecution />);

    await user.click(await screen.findByRole("button", { name: "Open Compute settings" }));

    expect(invokeMock).toHaveBeenCalledWith("open_settings_window", { section: "global/compute" });
    expect(screen.queryByRole("button", { name: "Add" })).not.toBeInTheDocument();
  });

  it("RXU-FR-DEVC: a dev container project adds no provider, and the section says why", async () => {
    state = executorPoolState([executorView()], { devcontainer: true });
    render(<ProjectExecution />);

    expect(await screen.findByText(/dev container, which cannot run on another/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Add" })).not.toBeInTheDocument();
  });
});
