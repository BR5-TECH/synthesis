import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { CreatedCloudHost, Environment, MoveCheck, ProjectMove } from "../../types";

const api = vi.hoisted(() => ({
  listEnvironments: vi.fn(),
  connectEnvironment: vi.fn(),
  disconnectEnvironment: vi.fn(),
  retryEnvironment: vi.fn(),
  copySettingsToEnvironment: vi.fn(),
  setEnvironmentSecretMode: vi.fn(),
  listLaptopSshHosts: vi.fn(),
  listSshConfigHosts: vi.fn(),
  listTailscaleComputers: vi.fn(),
  checkProjectMove: vi.fn(),
  startProjectMove: vi.fn(),
  getProjectMove: vi.fn(),
  cancelProjectMove: vi.fn(),
  onProjectMoveChanged: vi.fn(),
  openProjectWindow: vi.fn(),
  pauseFactory: vi.fn(),
  suggestHostNeed: vi.fn(),
  findHostOffers: vi.fn(),
  createCloudHost: vi.fn(),
  cancelCloudHostCreation: vi.fn(),
  deleteCloudHost: vi.fn(),
  listCloudHosts: vi.fn(),
  onCloudHostsChanged: vi.fn(),
  listComputeKinds: vi.fn(),
  listComputeProviders: vi.fn(),
  saveComputeProvider: vi.fn(),
  appendLogRecords: vi.fn(),
}));
vi.mock("../../api", () => api);
vi.mock("../../environmentEvents", () => ({
  onEnvironmentChanged: () => Promise.resolve(() => {}),
}));
const prefs = vi.hoisted(() => ({
  loadAppPreferences: vi.fn(),
  patchAppPreferences: vi.fn(),
  resetAppPreferencesCache: vi.fn(),
}));
vi.mock("../../state/appPreferences", () => prefs);

import { resetLogBufferForTest } from "../../logging";
import { resetCloudHostsForTest } from "../../state/cloudHosts";
import { refreshEnvironments, resetEnvironmentsForTest } from "../../state/environments";
import { resetToasts, visibleToasts } from "../../state/toasts";
import { cloudHost, hostOffer, idleOffer, NEED } from "../../test/cloudHostFixtures";
import { awsProvider, computeKinds, hetznerProvider } from "../../test/computeFixtures";
import { environment, HOST, OFFLINE } from "../environments/testEnvironment";
import { MoveProject, resetKeptDestinationForTest } from "./MoveProject";

const PROJECT = "/Users/me/acme";
const CHECK: MoveCheck = {
  blockers: [],
  goes: { branches: 4, drafts: 12, streams: 0, runs: 0 },
  stays: [{ kind: "ignored", names: [".env"] }],
};
const button = (name: string | RegExp) => screen.getByRole("button", { name });
/** Press a button when it can be pressed. */
const press = async (name: string | RegExp, user: Pick<typeof userEvent, "click"> = userEvent) => {
  const found = await screen.findByRole("button", { name });
  await waitFor(() => expect(found).toBeEnabled());
  await user.click(found);
};

/** What the backend tells of the move and of the cloud hosts. */
let tellMove: (move: Partial<ProjectMove>) => void = () => {};
let tellHosts: () => void = () => {};

async function show(over: Partial<Parameters<typeof MoveProject>[0]> = {}) {
  const props = {
    projectId: PROJECT,
    projectName: "acme",
    beforeMove: vi.fn().mockResolvedValue(true),
    onMoved: vi.fn().mockResolvedValue(undefined),
    onBusy: vi.fn(),
    onOpenRun: vi.fn(),
    onCommit: vi.fn(),
    onClose: vi.fn(),
    ...over,
  };
  render(<MoveProject {...props} />);
  await screen.findByRole("dialog");
  return props;
}

const saved = (...list: Environment[]) => api.listEnvironments.mockResolvedValue(list);

beforeEach(() => {
  resetEnvironmentsForTest();
  resetCloudHostsForTest();
  resetLogBufferForTest();
  resetKeptDestinationForTest();
  resetToasts();
  for (const mock of Object.values(api)) mock.mockReset().mockResolvedValue(undefined);
  prefs.loadAppPreferences.mockReset().mockResolvedValue({});
  prefs.patchAppPreferences.mockReset().mockResolvedValue({});
  api.onProjectMoveChanged.mockImplementation(async (handler: (move: ProjectMove) => void) => {
    tellMove = (move) =>
      act(() => handler({ project: PROJECT, to: "b01d", step: "code", waits: false, ...move }));
    return () => {};
  });
  api.onCloudHostsChanged.mockImplementation(async (handler: () => void) => {
    tellHosts = () => act(handler);
    return () => {};
  });
  api.listLaptopSshHosts.mockResolvedValue([]);
  api.listSshConfigHosts.mockResolvedValue([]);
  api.checkProjectMove.mockResolvedValue(CHECK);
  api.listCloudHosts.mockResolvedValue([]);
  api.listComputeKinds.mockResolvedValue(computeKinds());
  api.listComputeProviders.mockResolvedValue([hetznerProvider(), awsProvider()]);
  api.suggestHostNeed.mockResolvedValue({ need: NEED, source: "dev_container" });
  api.findHostOffers.mockResolvedValue([
    { providerId: "cp-hz", label: "Cloud", offers: [hostOffer()] },
    { providerId: "cp-aws", label: "Amazon", offers: [idleOffer()] },
  ]);
  saved(environment(), environment({ id: "0ff1", name: "Office Mac", ...OFFLINE }));
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  resetEnvironmentsForTest();
  resetCloudHostsForTest();
  resetLogBufferForTest();
});

describe("a move to a computer that is there", () => {
  it("MPU-FR-GMOC, MPU-FR-CQCS, MPU-FR-HLRZ, MPU-FR-HKZR, MPU-FR-QAXE, MPU-FR-NLYY, MPU-FR-RTHN: one press moves the project to the connected environment", async () => {
    const props = await show();
    expect(await screen.findByText("4 branches, 12 drafts, and discussions")).toBeVisible();
    expect(screen.getByText(/The copy on this computer stays as it is\. Nothing is pushed/)).toBeVisible();
    expect(screen.getByRole("radio", { name: /^Build box/ })).toBeChecked();
    // The edits are written before the check, and again before the move.
    expect(props.beforeMove).toHaveBeenCalledTimes(1);

    await press("Move to Build box");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalledWith(PROJECT, "b01d", false));
    expect(props.beforeMove).toHaveBeenCalledTimes(2);
    expect(prefs.patchAppPreferences).toHaveBeenCalledWith({ lastMoveDestination: "b01d" });
    expect(screen.getByRole("dialog", { name: "Moving acme to Build box" })).toBeVisible();
    expect(props.onBusy).toHaveBeenLastCalledWith(true);

    tellMove({ done: 184_000_000, total: 412_000_000 });
    expect(screen.getByText("184 MB of 412 MB")).toBeVisible();
    // Only Cancel ends it.
    await userEvent.keyboard("{Escape}");
    expect(props.onClose).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Close" })).toBeNull();

    const left = [{ name: "2", reason: "mcp_needs_trust" }];
    tellMove({ step: "open", opened: { project: "remote://b01d/home/me/acme", left } });
    await waitFor(() => expect(props.onClose).toHaveBeenCalledTimes(1));
    expect(props.onMoved).toHaveBeenCalledTimes(1);
    expect(props.onMoved).toHaveBeenCalledWith({
      project: "remote://b01d/home/me/acme",
      place: "Build box",
      left,
    });
  });

  it("MPU-FR-GMOC: the last destination is selected, and an environment that is not connected connects first", async () => {
    prefs.loadAppPreferences.mockResolvedValue({ lastMoveDestination: "0ff1" });
    const office = environment({ id: "0ff1", name: "Office Mac" });
    api.connectEnvironment.mockResolvedValue({ environment: office, sshHost: null, failure: null });
    await show();
    await press("Move to Office Mac");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalledWith(PROJECT, "0ff1", false));
    expect(api.connectEnvironment).toHaveBeenCalledWith({ environment: "0ff1" });
  });

  it("MPU-FR-QVKR, RNU-FR-FRST: a new host says what it gets, and the move goes on by itself", async () => {
    saved();
    api.listSshConfigHosts.mockResolvedValue([
      { alias: "lab", host: "10.0.0.7", user: "", port: 22, keyPath: "", jump: "", proxyCommand: "" },
    ]);
    const fresh = environment({ id: "e5", name: "lab", host: { ...HOST, hasSettings: false } });
    api.connectEnvironment.mockResolvedValue({ environment: fresh, sshHost: null, failure: null });
    const notCopied = [{ name: "docker", reason: "docker_not_found" }];
    api.copySettingsToEnvironment.mockResolvedValue(notCopied);
    const props = await show();
    expect(await screen.findByText(/installs its service in/)).toHaveTextContent(
      "Synthesis installs its service in ~/.synthesis-host on the host, and copies the settings and the keys of this computer.",
    );
    await press("Move to lab");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalledWith(PROJECT, "e5", false));
    expect(api.copySettingsToEnvironment).toHaveBeenCalledWith("e5", expect.any(Array));
    tellMove({ to: "e5", step: "open", opened: { project: "remote://e5/a", left: [] } });
    await waitFor(() =>
      expect(props.onMoved).toHaveBeenCalledWith(expect.objectContaining({ left: notCopied })),
    );
  });

  it("MPU-FR-CQCS: a project of a host goes back to this computer first", async () => {
    const id = "remote://b01d/home/me/acme";
    api.checkProjectMove.mockResolvedValue({ ...CHECK, laptopCopy: { path: PROJECT, behind: 2 } });
    await show({ projectId: id });
    expect(await screen.findByText(`${PROJECT}, 2 commits behind`)).toBeVisible();
    // The host that has the project is no destination.
    expect(screen.queryByRole("radio", { name: /^Build box/ })).toBeNull();
    expect(screen.getByText("Stays there")).toBeVisible();
    await press("Move to this computer");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalledWith(id, "laptop", false));
    expect(prefs.patchAppPreferences).not.toHaveBeenCalled();
  });

  it("MPU-FR-RTHN: edits that cannot be written start nothing", async () => {
    const props = await show({ beforeMove: vi.fn().mockResolvedValue(false) });
    await screen.findByRole("radio", { name: /^Build box/ });
    await waitFor(() => expect(props.beforeMove).toHaveBeenCalled());
    await act(async () => {});
    expect(api.checkProjectMove).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Move to Build box" })).toBeDisabled();
  });

  it("MPU-FR-QAXE: a dialog that opens again shows the move that runs, and Cancel ends it", async () => {
    api.getProjectMove.mockResolvedValue({
      project: PROJECT,
      to: "b01d",
      step: "records",
      waits: false,
    } satisfies ProjectMove);
    const props = await show();
    await press("Cancel");
    expect(api.cancelProjectMove).toHaveBeenCalledWith(PROJECT);
    expect(button("Cancelling…")).toHaveAttribute("aria-disabled", "true");
    expect(props.onClose).not.toHaveBeenCalled();
    tellMove({ failure: { code: "move_cancelled", message: "Cancelled." } });
    await waitFor(() => expect(props.onClose).toHaveBeenCalledTimes(1));
    expect(api.deleteCloudHost).not.toHaveBeenCalled();
  });
});

describe("what stops a move", () => {
  it("MPU-FR-IZDQ, MPU-FR-CVUD: shows the blockers in place of the list, and brings it back after the last one", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const run = { kind: "run" as const, runId: "g-1", title: "Rate limits" };
    const factory = { kind: "factory" as const };
    api.checkProjectMove.mockResolvedValue({ ...CHECK, blockers: [run, factory, { kind: "uncommitted", count: 5 }] });
    const props = await show();
    expect(await screen.findByText("3 things to finish before the move")).toBeVisible();
    expect(screen.getByText("Build box")).toBeVisible();
    expect(screen.queryByRole("radio")).toBeNull();
    expect(button("Move to Build box")).toBeDisabled();

    await user.click(button("Open run: Run “Rate limits” did not end"));
    expect(props.onOpenRun).toHaveBeenCalledWith("g-1");
    await user.click(button("Commit: 5 files are not committed"));
    expect(props.onCommit).toHaveBeenCalledTimes(1);

    api.pauseFactory.mockImplementation(async () => {
      api.checkProjectMove.mockResolvedValue({ ...CHECK, blockers: [run] });
    });
    await user.click(button("Pause: The Factory is on"));
    expect(api.pauseFactory).toHaveBeenCalledWith("author");
    expect(await screen.findByText("1 thing to finish before the move")).toBeVisible();

    api.checkProjectMove.mockResolvedValue(CHECK);
    await act(() => vi.advanceTimersByTimeAsync(3000));
    expect(screen.getByRole("radio", { name: /^Build box/ })).toBeChecked();
    expect(button("Move to Build box")).toBeEnabled();
    // MPU-FR-NHSG.
    expect(screen.getByText("Nothing stops the move now.")).toHaveAttribute("role", "status");
  });

  it("MPU-FR-CVUD: the next opening after an action has the same destination", async () => {
    await show();
    await userEvent.click(await screen.findByRole("radio", { name: /^Office Mac/ }));
    api.checkProjectMove.mockResolvedValue({ ...CHECK, blockers: [{ kind: "uncommitted", count: 1 }] });
    api.getProjectMove.mockResolvedValue(null);
    api.startProjectMove.mockRejectedValue({ code: "move_blocked", message: "x", blockers: [] });
    api.connectEnvironment.mockResolvedValue({
      environment: environment({ id: "0ff1", name: "Office Mac" }),
      sshHost: null,
      failure: null,
    });
    await press("Move to Office Mac");
    await press("Commit: 1 file is not committed");
    cleanup();
    api.checkProjectMove.mockResolvedValue(CHECK);
    prefs.loadAppPreferences.mockResolvedValue({});
    await show();
    expect(await screen.findByRole("radio", { name: /^Office Mac/ })).toBeChecked();
    // It counts one time.
    cleanup();
    await show();
    expect(await screen.findByRole("radio", { name: /^Build box/ })).toBeChecked();
  });

  it("MPU-FR-QAXE: a cancel that does not arrive can be tried again, and one before the start starts nothing", async () => {
    api.cancelProjectMove.mockRejectedValueOnce("internal: x");
    let written: (ok: boolean) => void = () => {};
    const beforeMove = vi.fn().mockResolvedValueOnce(true);
    beforeMove.mockImplementationOnce(() => new Promise<boolean>((resolve) => (written = resolve)));
    const props = await show({ beforeMove });
    await press("Move to Build box");
    await press("Cancel");
    await act(async () => written(true));
    await waitFor(() => expect(props.onClose).toHaveBeenCalledTimes(1));
    expect(api.startProjectMove).not.toHaveBeenCalled();
    cleanup();

    await show();
    await press("Move to Build box");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalled());
    await press("Cancel");
    expect(await screen.findByRole("button", { name: "Cancel" })).toHaveAttribute("aria-disabled", "false");
    await press("Cancel");
    expect(api.cancelProjectMove).toHaveBeenCalledTimes(2);
  });

  it("MPU-FR-RTHN: a write that throws does not lock the dialog", async () => {
    const beforeMove = vi.fn().mockResolvedValueOnce(true).mockRejectedValueOnce("io_error: The disk is full.");
    const props = await show({ beforeMove });
    await press("Move to Build box");
    expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
    await userEvent.keyboard("{Escape}");
    expect(props.onClose).toHaveBeenCalledTimes(1);
  });

  it("MPU-FR-KVHF: two copies that both changed", async () => {
    const props = await show();
    await press("Move to Build box");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalled());
    const copy = "remote://b01d/home/me/acme";
    const failure = {
      code: "move_diverged",
      message: "x",
      copy,
      diverged: [{ kind: "branch" as const, name: "main", source: 3, destination: 2 }],
    };
    tellMove({ failure });
    expect(screen.getByRole("dialog", { name: "Build box has another copy of acme" })).toBeVisible();
    expect(screen.getByRole("row", { name: "Branch main 3 new commits 2 new commits" })).toBeVisible();
    await press("Move to a new folder");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenLastCalledWith(PROJECT, "b01d", true));

    tellMove({ failure });
    await press("Open the copy on Build box");
    expect(api.openProjectWindow).toHaveBeenCalledWith(copy);
    await waitFor(() => expect(props.onClose).toHaveBeenCalledTimes(1));
  });

  it("MPU-FR-LRGE: a failure says that the project is still here, and what starts is refused as an object", async () => {
    api.startProjectMove.mockRejectedValueOnce({ code: "move_no_space", message: "It needs 6 GB." });
    await show();
    await press("Move to Build box");
    expect(await screen.findByRole("alert")).toHaveTextContent("It needs 6 GB.");
    expect(screen.getByText("The project is still on this computer, and it did not change.")).toBeVisible();
    await press("Try again");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalledTimes(2));
    tellMove({ failure: { code: "move_failed", message: "No." } });
    await press("Back");
    expect(await screen.findByRole("radio", { name: /^Build box/ })).toBeChecked();
  });

  it("PMV-FR-HILL: a project that did not open here is tried again with no new move", async () => {
    const onMoved = vi.fn().mockRejectedValueOnce("environment_failed: No answer.").mockResolvedValue(undefined);
    const props = await show({ onMoved });
    await press("Move to Build box");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalled());
    tellMove({ step: "open", opened: { project: "remote://b01d/a", left: [] } });
    expect(await screen.findByRole("alert")).toHaveTextContent("No answer.");
    expect(screen.getByText(/The project is on Build box, and this window still shows/)).toBeVisible();
    await press("Try again");
    await waitFor(() => expect(props.onClose).toHaveBeenCalledTimes(1));
    expect(onMoved).toHaveBeenCalledTimes(2);
    expect(api.startProjectMove).toHaveBeenCalledTimes(1);
  });

  it("MPU-FR-YLXG: a lost connection says where the copy continues, and tries now", async () => {
    saved(environment({ state: "reconnecting", nextTryMs: Date.now() + 60_000 }), environment({ id: "0ff1", name: "Office Mac" }));
    api.getProjectMove.mockResolvedValue({
      project: PROJECT,
      to: "b01d",
      step: "code",
      done: 184_000_000,
      total: 412_000_000,
      waits: true,
    } satisfies ProjectMove);
    await show();
    expect(await screen.findByText(/No connection to Build box\. The copy continues at 184 MB\./)).toBeVisible();
    expect(screen.getByText(/^Next try in \d+ s\.$/)).toBeVisible();
    await press("Try now");
    expect(api.retryEnvironment).toHaveBeenCalledWith("b01d");
  });
});

describe("a move to a new VM", () => {
  const toVm = async () => userEvent.click(await screen.findByRole("radio", { name: "New VM" }));

  it("MPU-FR-PPCD, MPU-FR-HJOP, MPU-FR-IRNU, MPU-FR-NHSG: the need gives the cheapest match of each provider, and keeps the provider", async () => {
    api.listCloudHosts.mockResolvedValue([cloudHost({ providerId: "cp-aws" })]);
    await show();
    await toVm();
    expect(await screen.findByText("From the dev container of this project")).toBeVisible();
    // The provider of the last cloud host.
    const amazon = await screen.findByRole("radio", { name: /^Amazon/ });
    await waitFor(() => expect(amazon).toBeChecked());
    expect(button("Create VM and move, USD 0.48/h")).toBeEnabled();

    const memory = screen.getByRole("slider", { name: /^Memory/ });
    expect(memory).toHaveAttribute("aria-valuetext", "32 GB");
    const bigger = idleOffer({ serverType: "m7i.4xlarge", memoryGb: 64, hourly: 0.966 });
    api.findHostOffers.mockResolvedValue([
      { providerId: "cp-hz", label: "Cloud", offers: [hostOffer()] },
      { providerId: "cp-aws", label: "Amazon", offers: [bigger] },
    ]);
    fireEvent.change(memory, { target: { value: String(Number((memory as HTMLInputElement).value) + 1) } });
    expect(await screen.findByRole("button", { name: "Create VM and move, USD 0.97/h" })).toBeEnabled();
    expect(api.findHostOffers).toHaveBeenLastCalledWith({ ...NEED, memoryGb: 48 }, null);

    api.suggestHostNeed.mockResolvedValue({ need: { ...NEED, cpus: 10, memoryGb: 36 }, source: "laptop" });
    await press("Like this computer");
    await waitFor(() => expect(memory).toHaveAttribute("aria-valuetext", "36 GB"));
    expect(api.suggestHostNeed).toHaveBeenLastCalledWith(null);
  });

  it("MPU-FR-LMYG, MPU-FR-LUIU: another match and the nearest machine are choices too", async () => {
    const dedicated = hostOffer({ serverType: "ccx33", hourly: 0.08, cpu: "dedicated" });
    const nearest = { ...idleOffer({ serverType: "small", hourly: 0.2 }), misses: ["memory" as const] };
    api.findHostOffers.mockResolvedValue([
      { providerId: "cp-hz", label: "Cloud", offers: [hostOffer(), dedicated] },
      { providerId: "cp-aws", label: "Amazon", offers: [], nearest },
    ]);
    await show();
    await toVm();
    await press("All matches (2)");
    const group = screen.getByRole("radiogroup", { name: "Cloud, stays on" });
    await userEvent.click(within(group).getByRole("radio", { name: /Dedicated CPUs/ }));
    await userEvent.selectOptions(screen.getByLabelText("CPU type"), "dedicated");
    await waitFor(() =>
      expect(api.findHostOffers).toHaveBeenLastCalledWith({ ...NEED, cpu: "dedicated" }, null),
    );
    await press("Use this machine");
    expect(button("Create VM and move, EUR 0.0800/h")).toBeEnabled();

    expect(screen.getByText("Amazon has no machine with enough memory.")).toBeVisible();
    await press("Use the nearest machine of Amazon");
    expect(button("Create VM and move, USD 0.20/h")).toBeEnabled();
  });

  it("MPU-FR-VIIO: with no provider the need stays, and a token shows the machines in the same place", async () => {
    api.listComputeProviders.mockResolvedValue([]);
    api.findHostOffers.mockResolvedValue([]);
    api.saveComputeProvider.mockResolvedValue(hetznerProvider());
    await show();
    await toVm();
    expect(await screen.findByLabelText("API token")).toHaveFocus();
    expect(button("Create VM and move")).toBeDisabled();
    await userEvent.type(screen.getByLabelText("API token"), "  token ");
    api.listComputeProviders.mockResolvedValue([hetznerProvider()]);
    api.findHostOffers.mockResolvedValue([{ providerId: "cp-hz", label: "Cloud", offers: [hostOffer()] }]);
    await press("Show machines");
    expect(await screen.findByRole("button", { name: "Create VM and move, EUR 0.0360/h" })).toBeEnabled();
    expect(api.saveComputeProvider).toHaveBeenCalledWith(
      expect.objectContaining({ kind: "hetzner", secret: "token" }),
    );
    expect(screen.getByRole("slider", { name: /^CPUs/ })).toBeVisible();
  });

  it("MPU-FR-GMOC, GSS-FR-EJVZ: opens on a new VM where there is no computer, or where the last destination is a provider", async () => {
    saved();
    await show();
    expect(await screen.findByRole("radio", { name: "New VM" })).toBeChecked();
    cleanup();
    resetEnvironmentsForTest();
    saved(environment());
    prefs.loadAppPreferences.mockResolvedValue({ lastMoveDestination: "cp-aws" });
    await show();
    expect(await screen.findByRole("radio", { name: "New VM" })).toBeChecked();
    await waitFor(() => expect(screen.getByRole("radio", { name: /^Amazon/ })).toBeChecked());
    cleanup();
    // An id that nobody knows any more counts as none.
    prefs.loadAppPreferences.mockResolvedValue({ lastMoveDestination: "gone" });
    await show();
    expect(await screen.findByRole("radio", { name: /^Build box/ })).toBeChecked();
  });

  it("MPU-FR-LUIU: a provider that fails says why, and offers of an earlier need go away with a failure", async () => {
    api.findHostOffers.mockResolvedValue([
      { providerId: "cp-hz", label: "Cloud", offers: [hostOffer()] },
      { providerId: "cp-aws", label: "Amazon", offers: [], failure: { code: "login_required", message: "Sign in to AWS." } },
    ]);
    await show();
    await toVm();
    expect(await screen.findByText("Sign in to AWS.")).toBeVisible();
    expect(button("Sign in again: Amazon")).toBeEnabled();
    api.findHostOffers.mockRejectedValue("internal: The list was not read.");
    await userEvent.selectOptions(screen.getByLabelText("Location"), "asia");
    expect(await screen.findByRole("alert")).toHaveTextContent("The list was not read.");
    expect(button("Create VM and move")).toBeDisabled();
  });

  /** Create the VM, up to its set up. */
  async function creating() {
    let made: (created: CreatedCloudHost) => void = () => {};
    let refuse: (reason: string) => void = () => {};
    api.createCloudHost.mockImplementation(
      () =>
        new Promise((resolve, reject) => {
          made = resolve;
          refuse = reject;
        }),
    );
    const props = await show();
    await toVm();
    await press("Create VM and move, EUR 0.0360/h");
    expect(api.createCloudHost).toHaveBeenCalledWith("cp-hz", hostOffer(), "acme-vm", NEED, PROJECT);
    const host = cloudHost({
      providerId: "cp-hz",
      environment: undefined,
      state: "creating",
      phase: "set_up",
      detail: "Installing Docker",
    });
    api.listCloudHosts.mockResolvedValue([host]);
    tellHosts();
    expect(await screen.findByText("Installing Docker")).toBeVisible();
    return { props, host, made: () => made({ host, environment: "c10d" }), refuse: (why: string) => refuse(why) };
  }

  it("MPU-FR-QAXE, MPU-FR-LRGE, CLH-FR-YNAF: makes the VM, copies the settings, and moves. A failed move keeps the VM", async () => {
    const { made } = await creating();
    await act(async () => made());
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalledWith(PROJECT, "c10d", false));
    expect(api.copySettingsToEnvironment).toHaveBeenCalledWith("c10d", expect.any(Array));
    tellMove({ to: "c10d", failure: { code: "move_failed", message: "No." } });
    expect(await screen.findByText("The VM stays and costs EUR 0.0360/h.")).toBeVisible();
    await press("Delete the VM");
    await waitFor(() => expect(api.deleteCloudHost).toHaveBeenCalledWith("clh-1"));
    expect(await screen.findByRole("radio", { name: "Your computers" })).toBeChecked();
  });

  it("MPU-FR-QAXE, CLH-FR-BUPP: a cancel during the creation deletes the VM, and a refusal shows with the machines", async () => {
    const { host, refuse } = await creating();
    await press("Cancel and delete the VM");
    await waitFor(() => expect(api.cancelCloudHostCreation).toHaveBeenCalledWith(host.id));
    await act(async () => refuse("cancelled: The creation was cancelled."));
    expect(await screen.findByRole("radio", { name: "New VM" })).toBeChecked();
    expect(screen.queryByRole("alert")).toBeNull();

    api.createCloudHost.mockRejectedValue("capacity_unavailable: No free machine now.");
    await press("Create VM and move, EUR 0.0360/h");
    expect(await screen.findByRole("alert")).toHaveTextContent("No free machine now.");
    expect(api.startProjectMove).not.toHaveBeenCalled();
  });

  it("MPU-FR-QAXE: a cancel of the move ends the move first, and then deletes its VM", async () => {
    const { props, made } = await creating();
    await act(async () => made());
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalled());
    await press("Cancel and delete the VM");
    expect(api.cancelProjectMove).toHaveBeenCalledWith(PROJECT);
    expect(api.deleteCloudHost).not.toHaveBeenCalled();
    // A delete that does not work keeps the dialog, because the VM still costs.
    api.deleteCloudHost.mockRejectedValueOnce("login_required: Sign in first.");
    tellMove({ to: "c10d", failure: { code: "move_cancelled", message: "x" } });
    expect(await screen.findByText("Sign in first.")).toBeVisible();
    expect(screen.getByText("The VM stays and costs EUR 0.0360/h.")).toBeVisible();
    expect(props.onClose).not.toHaveBeenCalled();
    await press("Delete the VM");
    await waitFor(() => expect(api.deleteCloudHost).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByText(/The VM stays/)).toBeNull());
  });

  it("MPU-FR-LRGE, MPU-FR-IZDQ: a blocker after the VM is made leads to the same VM, and to no second one", async () => {
    const { props, made } = await creating();
    saved(environment(), environment({ id: "c10d", name: "acme-vm" }));
    await act(async () => made());
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalled());
    await act(refreshEnvironments);
    api.checkProjectMove.mockResolvedValue(CHECK);
    tellMove({ to: "c10d", failure: { code: "move_blocked", message: "x" } });
    expect(await screen.findByText("The VM stays and costs EUR 0.0360/h.")).toBeVisible();
    await press("Move to acme-vm");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalledTimes(2));
    expect(api.startProjectMove).toHaveBeenLastCalledWith(PROJECT, "c10d", false);
    expect(api.createCloudHost).toHaveBeenCalledTimes(1);

    // An edit that cannot be written closes the dialog, and the VM still costs.
    tellMove({ to: "c10d", failure: { code: "move_failed", message: "No." } });
    vi.mocked(props.beforeMove).mockResolvedValue(false);
    await press("Try again");
    await waitFor(() => expect(visibleToasts()[0]?.key).toBe("vm-stays"));
  });
});
