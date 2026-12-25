import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { ProjectExecution } from "./ProjectExecution";
import {
  awsProvider,
  computeKinds,
  executorPoolState,
  executorView,
  hetznerProvider,
  sshExecutor,
} from "../../test/computeFixtures";
import { setWindowProjectId } from "../../api/invoke";
import { resetLogBufferForTest } from "../../logging";
import { resetEnvironmentsForTest } from "../../state/environments";
import type { ExecutorPool, ExecutorPoolState, ExecutorView, ProjectSize } from "../../types/compute";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

let state: ExecutorPoolState;
let refusal: string | null;
let ownSize: ProjectSize | null;
const saved = () =>
  invokeMock.mock.calls
    .filter(([name]) => name === "save_executor_pool")
    .map(([, args]) => (args as { pool: ExecutorPool }).pool);

const cloud = (over: Partial<ExecutorView> = {}) =>
  executorView({ providerId: "cp-hz", label: "Cloud", kind: "vm_provider", ...over });

/** What the backend answers after a save: the executors in the new order. */
function stored(pool: ExecutorPool): ExecutorPoolState {
  const known = [...state.executors, sshExecutor(), cloud()];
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
  ownSize = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string, args?: { pool: ExecutorPool }) => {
    switch (command) {
      case "list_environments":
        return Promise.resolve([{ id: "b01d", name: "Build box" }]);
      case "append_log_records":
      case "open_settings_window":
        return Promise.resolve();
      case "load_machine_size":
        return Promise.resolve(ownSize);
      case "list_compute_kinds":
        return Promise.resolve(computeKinds());
      case "list_compute_providers":
        return Promise.resolve([hetznerProvider(), awsProvider({ loginRequired: true })]);
      case "start_compute_sign_in":
        return Promise.resolve({ signInId: "s1", accounts: [] });
      case "test_compute_provider":
        return Promise.resolve({ missing: [], price: { hourly: 0.012, currency: "EUR" } });
      case "quote_machine_size":
        return Promise.resolve({ price: { hourly: 0.5, currency: "EUR" }, extraCost: false, terms: "t" });
      case "save_compute_provider":
      case "save_machine_size":
      case "confirm_compute_spend":
        return Promise.resolve(hetznerProvider());
      case "load_executor_pool":
        return Promise.resolve(state);
      case "save_executor_pool":
        return refusal ? Promise.reject(new Error(refusal)) : Promise.resolve(stored(args!.pool));
      default:
        return Promise.reject(new Error(`unexpected command ${command}`));
    }
  });
});

const addCloud = async (user: ReturnType<typeof userEvent.setup>) => {
  await user.click(await screen.findByRole("button", { name: "Add Cloud" }));
};
const row = (name: string) => screen.findByRole("listitem", { name });

describe("Project settings, Execution", () => {
  it("RXU-FR-TRGT, RXU-FR-LEAV, RXU-FR-NOIS, RXU-FR-SLEP: a provider in the pool states what leaves and what a closed laptop does", async () => {
    const user = userEvent.setup();
    render(<ProjectExecution />);
    await row("This machine");
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();

    await addCloud(user);

    const note = await screen.findByRole("note");
    for (const part of [/source code/, /prompts/, /credential of the agent/]) {
      expect(note).toHaveTextContent(part);
    }
    expect(screen.getByText(/Microsandbox and the local isolation settings/)).toBeVisible();
    expect(screen.getByText(/finishes there\. The next step of the run waits/)).toBeVisible();
    await user.click(screen.getByRole("radio", { name: /^Build/ }));
    const executors = [{ providerId: null }, { providerId: "cp-hz" }];
    await waitFor(() =>
      expect(saved()).toEqual([
        { executors, imageDelivery: "auto" },
        { executors, imageDelivery: "build" },
      ]),
    );
  });

  it("RXU-FR-BACP: each executor that makes virtual machines has its own size", async () => {
    state = executorPoolState([executorView(), cloud()], {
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

    await addCloud(user);

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Codex in login folder mode cannot run on another machine.",
    );
    expect(screen.queryByRole("listitem", { name: "Cloud" })).toBeNull();
  });

  it("RXU-FR-RYVS, RXU-FR-ACQN: one act adds a provider that is set up already or starts the flow of a kind, and the focus comes back", async () => {
    const user = userEvent.setup();
    render(<ProjectExecution />);
    await addCloud(user);
    expect(await row("Cloud")).toBeVisible();
    expect(screen.getByRole("status")).toHaveTextContent("Cloud is added.");
    const kinds = within(screen.getByRole("group", { name: "Add a machine" }));
    await waitFor(() => expect(kinds.queryByRole("button", { name: "Add Cloud" })).toBeNull());

    cleanup();
    state = executorPoolState([executorView()], { available: [] });
    render(<ProjectExecution />);
    const aws = { name: "AWS…" };
    await user.click(await screen.findByRole("button", aws));
    const flow = within(screen.getByRole("region", { name: "Add a machine" }));
    expect(await flow.findByRole("heading", { name: "AWS" })).toBeVisible();
    await user.click(await flow.findByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("button", aws)).toHaveFocus();
    expect(invokeMock).not.toHaveBeenCalledWith("open_settings_window", expect.anything());
  });

  it("RXU-FR-XJOD, RXU-FR-FYIR: the price that an executor waits for is confirmed with one press, for its provider or for the size of this project", async () => {
    const user = userEvent.setup();
    const refused = cloud({ state: "not_eligible", message: "No price.", code: "spend_not_confirmed" });
    state = executorPoolState([executorView(), refused]);
    render(<ProjectExecution />);
    const use = await screen.findByRole("button", { name: "Use Cloud at EUR 0.0120/h" });
    state = executorPoolState([executorView(), cloud()]);
    await user.click(use);
    await waitFor(() =>
      expect(screen.getByText(/^Cloud is corrected\. The runs that stopped there continue/)).toBeVisible(),
    );
    expect(invokeMock).toHaveBeenCalledWith("confirm_compute_spend", {
      id: "cp-hz",
      price: { hourly: 0.012, currency: "EUR" },
    });

    cleanup();
    const size = { serverType: "cx43" };
    ownSize = { size, price: null, architecture: null, extraCost: false, confirmed: false };
    state = executorPoolState([executorView(), refused], { vmProviders: [] });
    render(<ProjectExecution />);
    await user.click(await screen.findByRole("button", { name: "Use Cloud at EUR 0.50/h" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("save_machine_size", {
        providerId: "cp-hz",
        size,
        quote: expect.objectContaining({ terms: "t" }),
      }),
    );
  });

  it("RXU-FR-DEVC: a dev container project adds no provider, and the section says why", async () => {
    state = executorPoolState([executorView()], { devcontainer: true });
    render(<ProjectExecution />);

    expect(await screen.findByText(/dev container, which cannot run on another/)).toBeVisible();
    expect(screen.queryByRole("group", { name: "Add a machine" })).not.toBeInTheDocument();
  });
});
