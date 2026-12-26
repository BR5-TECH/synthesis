/** What a window of an environment shows: its line, its layer, and its badge. */
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Environment } from "../../types";

const api = vi.hoisted(() => ({
  listEnvironments: vi.fn(),
  retryEnvironment: vi.fn(),
  connectEnvironment: vi.fn(),
  disconnectEnvironment: vi.fn(),
  listChangedSettings: vi.fn(),
  listEndedWhileAway: vi.fn(),
  openProjectAtPath: vi.fn(),
  stopEnvironmentProject: vi.fn(),
  listGraduationQueue: vi.fn(),
  resetEnvironmentSecrets: vi.fn(),
  updateEnvironmentService: vi.fn(),
  listCloudHosts: vi.fn(),
  listComputeProviders: vi.fn(),
  onCloudHostsChanged: vi.fn(),
  appendLogRecords: vi.fn(),
}));
vi.mock("../../api", () => api);

const bus = vi.hoisted(() => ({
  changed: (_change: unknown) => {},
  resynced: () => {},
  continued: () => {},
  taken: (_by: string) => {},
}));
vi.mock("../../environmentEvents", () => {
  const follow = (name: keyof typeof bus) => (handler: () => void) => {
    bus[name] = handler;
    return Promise.resolve(() => {});
  };
  return {
    onEnvironmentChanged: follow("changed"),
    onProjectResynced: follow("resynced"),
    onProjectContinued: follow("continued"),
    onProjectTaken: follow("taken"),
  };
});

import { resetLogBufferForTest } from "../../logging";
import { resetCloudHostsForTest } from "../../state/cloudHosts";
import { resetEnvironmentsForTest } from "../../state/environments";
import { resetResyncForTest } from "../../state/resync";
import { cloudHost } from "../../test/cloudHostFixtures";
import { awsProvider } from "../../test/computeFixtures";
import { EnvironmentBadge } from "./EnvironmentBadge";
import { ConnectionLine, EnvironmentLayer } from "./EnvironmentLayer";
import { environment, HOST } from "./testEnvironment";

const tell = (change: Environment) => act(() => bus.changed(change));
const lost = (over: Partial<Environment> = {}) =>
  environment({ state: "reconnecting", transport: null, ...over });
const ended = (runId: string, state: string, title: string) => ({
  project: "/home/me/acme",
  runId,
  title,
  state,
  atMs: 1_700_000_000_000,
});

beforeEach(() => {
  resetEnvironmentsForTest();
  resetCloudHostsForTest();
  resetResyncForTest();
  resetLogBufferForTest();
  for (const mock of Object.values(api)) mock.mockReset().mockResolvedValue(undefined);
  api.listEnvironments.mockResolvedValue([environment()]);
  api.listEndedWhileAway.mockResolvedValue([]);
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  resetEnvironmentsForTest();
  resetResyncForTest();
  resetLogBufferForTest();
});

describe("the line of a lost connection", () => {
  it("RNU-FR-LOST: says that the runs go on, counts to the next try, and goes with the link", async () => {
    vi.useFakeTimers({ now: 1_000_000 });
    render(<ConnectionLine environment="b01d" />);
    await act(async () => {});
    expect(screen.queryByRole("status")).toBeNull();

    tell(lost({ nextTryMs: 1_008_000 }));
    const line = screen.getByRole("status");
    expect(line).toHaveTextContent("No connection to Build box. Runs continue there. Next try in 8 s.");
    act(() => vi.advanceTimersByTime(3_000));
    expect(line).toHaveTextContent("Next try in 5 s.");
    fireEvent.click(screen.getByRole("button", { name: "Try now" }));
    expect(api.retryEnvironment).toHaveBeenLastCalledWith("b01d");

    tell(lost({ nextTryMs: null }));
    expect(line).toHaveTextContent("Trying now.");
    // RNU-FR-YGYV.
    tell(lost({ step: "approve", approval: "https://login.example.com/a/1f2" }));
    expect(line).toHaveTextContent(/^No connection to Build box\. Runs continue there\.Build box asks you to approve this connection on login/);
    expect(screen.getByRole("button", { name: "Open in browser" })).toBeInTheDocument();
    tell(
      lost({ state: "failed", failure: { code: "environment_identity_mismatch", message: "Another service answers.", fatal: true } }),
    );
    expect(line).toHaveTextContent("No connection to Build box. Another service answers.");
    const fingerprint = "SHA256:other";
    const failure = { code: "host_key_mismatch", message: "x", fatal: true, fingerprint };
    tell(lost({ state: "failed", failure }));
    expect(line).toHaveTextContent(/answers with another key than before.*SHA256:other/);
    fireEvent.click(screen.getByRole("button", { name: "Trust the new key" }));
    expect(api.connectEnvironment).toHaveBeenCalledWith({
      environment: "b01d",
      confirmedKey: fingerprint,
    });
    tell(lost({ state: "disconnected" }));
    expect(line).toHaveTextContent("This window is disconnected from Build box. Runs continue there.");
    expect(screen.getByRole("button", { name: "Connect" })).toBeInTheDocument();
    tell(environment());
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("RNC-FR-RETR: the return of the network starts a try", async () => {
    render(<ConnectionLine environment="b01d" />);
    await waitFor(() => expect(api.listEnvironments).toHaveBeenCalled());
    fireEvent(window, new Event("online"));
    expect(api.retryEnvironment).toHaveBeenCalledWith(null);
  });

  it("RNU-FR-LOCK: a connected host with locked secrets offers the reset", async () => {
    api.listEnvironments.mockResolvedValue([environment({ host: { ...HOST, locked: true } })]);
    render(<ConnectionLine environment="b01d" />);
    expect(await screen.findByText(/The secrets of Build box are locked/)).toBeVisible();
    expect(screen.getByRole("button", { name: "Reset the secrets…" })).toBeVisible();
  });
});

describe("the layer over the project", () => {
  const show = async () => {
    const onOpenRun = vi.fn();
    const onClose = vi.fn();
    render(
      <EnvironmentLayer
        environment="b01d"
        project="/home/me/acme"
        projectId="remote://b01d/home/me/acme"
        projectName="acme"
        onOpenRun={onOpenRun}
        onClose={onClose}
      />,
    );
    await waitFor(() => expect(api.listEndedWhileAway).toHaveBeenCalledTimes(1));
    return { onOpenRun, onClose };
  };

  it("RNU-FR-AWAY, RNU-FR-CNTN, RNV-FR-AWAY: an open and a reconnection show what ended, and a row opens its run", async () => {
    api.listEndedWhileAway
      .mockResolvedValueOnce([ended("g-1", "completed", "Add the export")])
      .mockResolvedValueOnce([ended("g-2", "awaiting_author", "Move the cache")]);
    const { onOpenRun } = await show();
    expect(await screen.findByRole("button", { name: /Add the export.*Completed/ })).toBeVisible();

    act(() => bus.continued());
    // The host tells a run one time, so the first one stays in the list.
    const second = await screen.findByRole("button", { name: /Move the cache.*Asks you a question/ });
    expect(screen.getByRole("button", { name: /Add the export/ })).toBeVisible();
    await userEvent.click(second);
    expect(onOpenRun).toHaveBeenCalledWith("g-2");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("RNU-FR-TAKN: names the other computer, takes the project back, and reads the state again", async () => {
    api.openProjectAtPath.mockRejectedValueOnce("environment_disconnected: No connection.");
    const { onClose } = await show();
    act(() => bus.taken("Office Mac"));
    const dialog = screen.getByRole("alertdialog");
    expect(dialog).toHaveTextContent("Office Mac shows this project now.");
    await userEvent.click(screen.getByRole("button", { name: "Take it back" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("No connection.");
    await userEvent.click(screen.getByRole("button", { name: "Take it back" }));
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(api.openProjectAtPath).toHaveBeenLastCalledWith("remote://b01d/home/me/acme");
    await waitFor(() => expect(api.listEndedWhileAway).toHaveBeenCalledTimes(2));

    act(() => bus.taken("Office Mac"));
    await userEvent.click(screen.getByRole("button", { name: "Close the project here" }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("the badge", () => {
  const show = async (beforeStop = vi.fn().mockResolvedValue(true)) => {
    const onStopped = vi.fn();
    const onMove = vi.fn();
    render(
      <EnvironmentBadge
        environment="b01d"
        project="/home/me/acme"
        projectName="acme"
        onSettings={vi.fn()}
        onMove={onMove}
        beforeStop={beforeStop}
        onStopped={onStopped}
      />,
    );
    return { badge: await screen.findByRole("button", { name: /Build box/ }), beforeStop, onStopped, onMove };
  };

  it("RNU-FR-IXJM, RNU-FR-RCLK, MPU-FR-SJSH: a cloud host adds its machine and its price, and its line says that it starts", async () => {
    api.listCloudHosts.mockResolvedValue([cloudHost({ environment: "b01d" })]);
    api.listComputeProviders.mockResolvedValue([awsProvider()]);
    const { badge, onMove } = await show();
    await userEvent.click(badge);
    expect(await screen.findByText("Amazon, 8 CPUs, 32 GB")).toBeVisible();
    expect(screen.getByRole("menu")).toHaveTextContent("CostUSD 0.48/hWhen idleStops after 30 minutes");
    await userEvent.click(screen.getByRole("menuitem", { name: "Move project…" }));
    expect(onMove).toHaveBeenCalledTimes(1);

    render(<ConnectionLine environment="b01d" />);
    tell(lost({ step: "start_machine" }));
    expect(screen.getByRole("status")).toHaveTextContent("Build box was stopped. It starts now");
  });

  it("RNU-FR-BADG, RNU-FR-MENU, RNU-FR-SLOW: shows the state in words, and the menu shows the connection", async () => {
    const { badge } = await show();
    expect(badge).toHaveTextContent("Build boxSSH");
    await userEvent.click(badge);
    expect(screen.getByRole("menu")).toHaveTextContent("Addressbuild.example.comDelay12 ms");
    expect(screen.getByRole("menu")).toHaveTextContent("Service4f2a9c77");
    await userEvent.click(screen.getByRole("menuitem", { name: "Reconnect" }));
    expect(api.retryEnvironment).toHaveBeenCalledWith("b01d");

    // RNU-FR-SLOW: in words, and the actions stay.
    tell(environment({ slow: true, delayMs: 640 }));
    expect(badge).toHaveTextContent("Build boxSlow connection");
    await userEvent.click(badge);
    expect(screen.getByRole("menu")).toHaveTextContent("Slow connection over SSHAddressbuild.example.comDelay640 ms");
    expect(screen.getByRole("menuitem", { name: /^Stop work/ })).toBeEnabled();
    await userEvent.click(badge);

    tell(lost({ slow: true }));
    expect(badge).toHaveTextContent("Reconnecting");
    await userEvent.click(badge);
    expect(screen.getByRole("menuitem", { name: /^Stop work/ })).toBeDisabled();
  });

  it("RNU-FR-MENU: the stop names the runs, writes the changes first, and then closes the project", async () => {
    api.listGraduationQueue.mockResolvedValue({
      runs: [
        { id: "g-1", state: "working", title: "Add the export" },
        { id: "g-2", state: "completed", title: "Old work" },
      ],
    });
    const { badge, beforeStop, onStopped } = await show();
    beforeStop.mockResolvedValueOnce(false);
    const ask = async () => {
      await userEvent.click(badge);
      await userEvent.click(screen.getByRole("menuitem", { name: /^Stop work/ }));
      await screen.findByRole("list", { name: "Runs that stop" });
    };

    await ask();
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    // A change that cannot be written keeps the work.
    await userEvent.click(screen.getByRole("button", { name: "Stop and close" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(api.stopEnvironmentProject).not.toHaveBeenCalled();
    expect(badge).toHaveFocus();

    await ask();
    await userEvent.click(screen.getByRole("button", { name: "Stop and close" }));
    await waitFor(() => expect(onStopped).toHaveBeenCalledTimes(1));
    expect(api.stopEnvironmentProject).toHaveBeenCalledWith("b01d", "/home/me/acme");
  });
});
