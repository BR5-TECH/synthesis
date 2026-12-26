import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { EnvironmentStatus } from "../../types";

const api = vi.hoisted(() => ({
  listEnvironments: vi.fn(),
  listLaptopSshHosts: vi.fn(),
  listChangedSettings: vi.fn(),
  saveEnvironment: vi.fn(),
  removeEnvironment: vi.fn(),
  connectEnvironment: vi.fn(),
  disconnectEnvironment: vi.fn(),
  environmentStatus: vi.fn(),
  listPairedLaptops: vi.fn(),
  removePairedLaptop: vi.fn(),
  setEnvironmentSecretMode: vi.fn(),
  setDirectConnections: vi.fn(),
  pairConnectedLaptop: vi.fn(),
  createPairingCode: vi.fn(),
  copySettingsToEnvironment: vi.fn(),
  resetEnvironmentSecrets: vi.fn(),
  listSshConfigHosts: vi.fn(),
  listTailscaleComputers: vi.fn(),
  listRecentProjects: vi.fn(),
  listProjectsToClone: vi.fn(),
  resolveProjectAtPath: vi.fn(),
  openProjectWindow: vi.fn(),
  installEnvironmentTools: vi.fn(),
  listCloudHosts: vi.fn(),
  onCloudHostsChanged: vi.fn(),
  appendLogRecords: vi.fn(),
}));
vi.mock("../../api", () => api);
vi.mock("../../environmentEvents", () => ({
  onEnvironmentChanged: () => Promise.resolve(() => {}),
}));

import { resetLogBufferForTest } from "../../logging";
import { resetCloudHostsForTest } from "../../state/cloudHosts";
import { resetEnvironmentsForTest } from "../../state/environments";
import { EnvironmentsSettings } from "./EnvironmentsSettings";
import { environment, HOST, OFFLINE } from "./testEnvironment";

const status = (over: Partial<EnvironmentStatus> = {}): EnvironmentStatus => ({
  host: HOST,
  secretMode: "locked",
  locked: false,
  direct: { enabled: false, address: "0.0.0.0", port: 7421 },
  paired: false,
  addresses: ["192.0.2.7"],
  tailscale: "not_installed",
  openProjects: [],
  work: [],
  turns: [],
  autostart: "on",
  endsWithLogin: false,
  dockerWorks: true,
  ...over,
});

beforeEach(() => {
  resetEnvironmentsForTest();
  resetCloudHostsForTest();
  resetLogBufferForTest();
  for (const mock of Object.values(api)) mock.mockReset().mockResolvedValue(undefined);
  api.listLaptopSshHosts.mockResolvedValue([]);
  api.listPairedLaptops.mockResolvedValue([]);
  api.listChangedSettings.mockResolvedValue([]);
  api.environmentStatus.mockResolvedValue(status());
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  resetEnvironmentsForTest();
  resetLogBufferForTest();
});

describe("Global settings, Environments", () => {
  it("RNU-FR-ENVS, RNC-FR-MRVY: the way and the own addresses are saved with the rest of the record, and a remove asks", async () => {
    const direct = { addresses: ["192.0.2.7"], port: 7421 };
    const ownAddresses = ["vpn.example.com"];
    api.listEnvironments.mockResolvedValue([environment({ ...OFFLINE, direct, ownAddresses })]);
    render(<EnvironmentsSettings />);
    const record = { id: "b01d", name: "Build box", way: "automatic", sshHost: "h1", ownAddresses };

    await userEvent.selectOptions(await screen.findByLabelText("Connection"), "direct_only");
    expect(api.saveEnvironment).toHaveBeenLastCalledWith({ ...record, way: "direct_only" });
    expect(screen.getByText(/^Known addresses of the host: 192\.0\.2\.7, port 7421\./)).toBeVisible();
    const addresses = screen.getByLabelText(/^Your addresses for the direct connection/);
    await userEvent.type(addresses, ", box.local:80");
    await userEvent.tab();
    expect(api.saveEnvironment).toHaveBeenLastCalledWith({
      ...record,
      ownAddresses: ["vpn.example.com", "box.local:80"],
    });
    // The settings of the service need a connection.
    expect(api.environmentStatus).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole("button", { name: "Remove from this computer…" }));
    expect(api.removeEnvironment).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(api.removeEnvironment).toHaveBeenCalledWith("b01d");
  });

  it("RNU-FR-KEEP, RNU-FR-DIRW, RNU-FR-CODE, RNC-FR-PSSH: the key of the secrets, direct connections, and a code", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    api.listEnvironments.mockResolvedValue([environment()]);
    api.setEnvironmentSecretMode.mockRejectedValueOnce("disk_full: The disk is full.");
    api.createPairingCode.mockResolvedValue({ code: "synthesis-pair-x", validMs: 600_000 });
    render(<EnvironmentsSettings />);

    await user.click(await screen.findByRole("radio", { name: /^Also on the host/ }));
    expect(api.setEnvironmentSecretMode).toHaveBeenCalledWith("b01d", "kept");
    expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
    expect(screen.getByRole("radio", { name: /^Only on my computers/ })).toBeChecked();

    const direct = { enabled: true, address: "0.0.0.0", port: 7421 };
    api.environmentStatus.mockResolvedValue(status({ direct, paired: true }));
    api.listPairedLaptops.mockResolvedValue([{ id: "l1", name: "Office Mac", lastSeenMs: 1 }]);
    api.removePairedLaptop.mockResolvedValue([]);
    expect(screen.queryByRole("option", { name: "Only Tailscale" })).toBeNull();
    const accept = screen.getByRole("checkbox", { name: /^Accept connections from the network/ });
    expect(accept).toHaveAccessibleName(/all the rights of the account me on this host, terminals included/);
    await user.click(accept);
    expect(api.setDirectConnections).toHaveBeenCalledWith("b01d", direct);
    // The computer that turns it on pairs itself.
    await waitFor(() => expect(api.pairConnectedLaptop).toHaveBeenCalledWith("b01d"));

    await user.click(await screen.findByRole("button", { name: "Remove Office Mac" }));
    expect(api.removePairedLaptop).toHaveBeenCalledWith("b01d", "l1");
    await waitFor(() =>
      expect(within(screen.getByRole("list", { name: "Paired computers" })).queryAllByRole("listitem")).toHaveLength(0),
    );

    await user.click(screen.getByRole("button", { name: "Pair another computer…" }));
    expect(await screen.findByText("synthesis-pair-x")).toBeVisible();
    act(() => vi.advanceTimersByTime(601_000));
    expect(screen.queryByText("synthesis-pair-x")).toBeNull();
  });

  it("RNU-FR-BPVJ: the author chooses where the host listens", async () => {
    api.listEnvironments.mockResolvedValue([environment()]);
    api.environmentStatus.mockResolvedValue(status({ tailscale: "stopped" }));
    render(<EnvironmentsSettings />);
    const place = await screen.findByLabelText("Listen on");
    const accept = screen.getByRole("checkbox", { name: /^Accept connections from the network/ });
    expect(place).toHaveDisplayValue("Each network");
    await userEvent.selectOptions(place, "One address");
    expect(accept).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Address"), "192.0.2.7");
    await userEvent.click(accept);
    const one = { enabled: true, address: "192.0.2.7", port: 7421 };
    expect(api.setDirectConnections).toHaveBeenLastCalledWith("b01d", one);
    await userEvent.selectOptions(place, "Only Tailscale");
    expect(screen.getByText(/Tailscale is not connected on the host now/)).toBeVisible();

    const direct = { enabled: true, address: "tailscale", port: 7421 };
    api.environmentStatus.mockResolvedValue(status({ tailscale: "running", direct }));
    await userEvent.click(accept);
    expect(api.setDirectConnections).toHaveBeenLastCalledWith("b01d", direct);
    await waitFor(() => expect(screen.queryByText(/not connected on the host/)).toBeNull());

    // An entry that was not applied is no part of the switch.
    await userEvent.selectOptions(screen.getByLabelText("Listen on"), "One address");
    await userEvent.click(
      screen.getByRole("checkbox", { name: /^Accept connections from the network/ }),
    );
    expect(api.setDirectConnections).toHaveBeenLastCalledWith("b01d", { ...direct, enabled: false });
  });

  it("RNU-FR-CHNG: a token that changed here is copied again with one press", async () => {
    api.listEnvironments.mockResolvedValue([environment()]);
    api.listChangedSettings.mockResolvedValueOnce(["github"]);
    api.copySettingsToEnvironment.mockResolvedValue([]);
    render(<EnvironmentsSettings />);
    expect(await screen.findByText(/changed on this computer after the last copy: GitHub/)).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Update on Build box" }));
    expect(api.copySettingsToEnvironment).toHaveBeenCalledWith("b01d", ["github"], true);
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Update on Build box" })).toBeNull(),
    );
  });

  it("RNU-FR-ENVS: a host that only a direct connection reaches says how it comes back", async () => {
    api.listEnvironments.mockResolvedValue([environment({ sshHost: undefined, keyNotKept: true })]);
    api.environmentStatus.mockResolvedValue(status({ autostart: "not_available" }));
    render(<EnvironmentsSettings />);
    expect(await screen.findByText(/start it there after a restart/)).toBeVisible();
    // RNV-FR-LCKD.
    expect(screen.getByRole("alert")).toHaveTextContent(/keychain of this computer did not store/);
  });

  it("RNU-FR-JQTP: the section connects in the dialog, where a key can be answered, and opens a project of the host", async () => {
    const record = environment(OFFLINE);
    api.listEnvironments.mockResolvedValue([record]);
    api.connectEnvironment
      .mockResolvedValueOnce({
        environment: record,
        sshHost: null,
        failure: { code: "host_key_unconfirmed", message: "x", fatal: true, fingerprint: "SHA256:k" },
      })
      .mockResolvedValueOnce({ environment: environment(), sshHost: null, failure: null });
    api.listRecentProjects.mockResolvedValue([
      { name: "acme", path: "remote://b01d/home/me/acme", lastOpenedAt: "" },
    ]);
    api.resolveProjectAtPath.mockImplementation(async (path: string) => ({ name: "acme", path }));
    render(<EnvironmentsSettings />);

    // The section lists the environments, so the button starts with the hosts.
    const add = await screen.findByRole("button", { name: "Connect to a remote environment…" });
    await userEvent.click(add);
    expect(screen.getByRole("dialog", { name: "Connect to a host" })).toBeVisible();
    await userEvent.keyboard("{Escape}");
    expect(add).toHaveFocus();

    await userEvent.click(screen.getByRole("button", { name: "Connect" }));
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({ environment: "b01d" });
    await userEvent.click(await screen.findByRole("button", { name: "Confirm and connect" }));
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      environment: "b01d",
      confirmedKey: "SHA256:k",
      confirmedHost: undefined,
    });
    await userEvent.click(await screen.findByRole("button", { name: "Open acme" }));
    await waitFor(() =>
      expect(api.openProjectWindow).toHaveBeenCalledWith("remote://b01d/home/me/acme"),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.disconnectEnvironment).not.toHaveBeenCalled();
  });

  it("RNU-FR-RHBU: services that end with the login are corrected with a button, and a command only where that fails", async () => {
    api.listEnvironments.mockResolvedValue([environment()]);
    api.environmentStatus.mockResolvedValue(status({ endsWithLogin: true }));
    api.installEnvironmentTools
      .mockResolvedValueOnce({ state: "by_hand", command: "sudo loginctl enable-linger me", left: [] })
      .mockResolvedValueOnce({ state: "installed", left: [] });
    render(<EnvironmentsSettings />);
    await userEvent.click(
      await screen.findByRole("button", { name: "Keep my programs running on Build box" }),
    );
    expect(api.installEnvironmentTools).toHaveBeenCalledWith("b01d", "linger", undefined);
    expect(await screen.findByText("sudo loginctl enable-linger me")).toBeVisible();
    api.environmentStatus.mockResolvedValue(status());
    await userEvent.click(screen.getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(screen.queryByText(/when you log out/)).toBeNull());
  });

  it.each([
    ["docker", { dockerWorks: false }, "Install on Build box"],
    ["linger", { endsWithLogin: true }, "Keep my programs running on Build box"],
  ])("RNU-FR-MWSE, RNV-FR-JTQK: %s asks for the password of sudo after the press", async (what, lacks, label) => {
    api.listEnvironments.mockResolvedValue([environment()]);
    api.environmentStatus.mockResolvedValue(status(lacks));
    api.installEnvironmentTools
      .mockResolvedValueOnce({ state: "needs_password", command: "sudo x", left: [] })
      .mockRejectedValueOnce("The host did not accept the password.")
      .mockResolvedValueOnce({ state: "installed", left: [] });
    render(<EnvironmentsSettings />);
    await userEvent.click(await screen.findByRole("button", { name: label }));
    const password = await screen.findByLabelText("Your password on Build box");
    expect(password).toHaveFocus();
    await userEvent.keyboard("wrong{Enter}");
    expect(await screen.findByText("The host did not accept the password.")).toBeVisible();
    expect(password).toHaveValue("");
    api.environmentStatus.mockResolvedValue(status());
    await userEvent.type(password, "right{Enter}");
    await waitFor(() => expect(screen.queryByLabelText("Your password on Build box")).toBeNull());
    expect(api.installEnvironmentTools.mock.calls).toEqual([
      ["b01d", what, undefined],
      ["b01d", what, "wrong"],
      ["b01d", what, "right"],
    ]);
  });

  it("RNU-FR-JQTP, RNU-FR-CKAT: a host with no Docker offers its installation at each visit, and not while its secrets are locked", async () => {
    api.listEnvironments.mockResolvedValue([environment()]);
    api.environmentStatus.mockResolvedValue(status({ dockerWorks: false, locked: true }));
    const shown = render(<EnvironmentsSettings />);
    await screen.findByText(/^me@build-box/);
    const install = { name: "Install on Build box" };
    expect(screen.queryByRole("button", install)).toBeNull();
    shown.unmount();

    api.environmentStatus.mockResolvedValue(status({ dockerWorks: false }));
    api.installEnvironmentTools.mockResolvedValue({ state: "installed", left: [] });
    render(<EnvironmentsSettings />);
    expect(await screen.findByText(/Docker does not work on the host yet/)).toBeVisible();
    api.environmentStatus.mockResolvedValue(status());
    await userEvent.click(screen.getByRole("button", install));
    expect(api.installEnvironmentTools).toHaveBeenCalledWith("b01d", "docker", undefined);
    expect(await screen.findByText("Docker is on Build box now.")).toBeVisible();
    expect(screen.queryByRole("button", install)).toBeNull();
  });
});
