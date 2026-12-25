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
  appendLogRecords: vi.fn(),
}));
vi.mock("../../api", () => api);
vi.mock("../../environmentEvents", () => ({
  onEnvironmentChanged: () => Promise.resolve(() => {}),
}));

import { resetLogBufferForTest } from "../../logging";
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
  ...over,
});

beforeEach(() => {
  resetEnvironmentsForTest();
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
    expect(screen.getByText(/^The host says that it answers on 192\.0\.2\.7, port 7421\./)).toBeVisible();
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
});
