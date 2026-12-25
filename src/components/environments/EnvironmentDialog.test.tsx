import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { EnvironmentChange } from "../../environmentEvents";
import type { ConnectAnswer, Environment, HostFolder } from "../../types";

const api = vi.hoisted(() => ({
  listEnvironments: vi.fn(),
  connectEnvironment: vi.fn(),
  disconnectEnvironment: vi.fn(),
  pairEnvironment: vi.fn(),
  listLaptopSshHosts: vi.fn(),
  listSshConfigHosts: vi.fn(),
  listTailscaleComputers: vi.fn(),
  listEnvironmentFolder: vi.fn(),
  cloneEnvironmentRepository: vi.fn(),
  resolveProjectAtPath: vi.fn(),
  createEnvironmentFolder: vi.fn(),
  copySettingsToEnvironment: vi.fn(),
  setEnvironmentSecretMode: vi.fn(),
  resetEnvironmentSecrets: vi.fn(),
  appendLogRecords: vi.fn(),
}));
vi.mock("../../api", () => api);
const openUrl = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

const bus = vi.hoisted(() => ({ handlers: new Set<(change: unknown) => void>() }));
vi.mock("../../environmentEvents", () => ({
  onEnvironmentChanged: (handler: (change: unknown) => void) => {
    bus.handlers.add(handler);
    return Promise.resolve(() => bus.handlers.delete(handler));
  },
}));

import { resetLogBufferForTest } from "../../logging";
import { resetEnvironmentsForTest } from "../../state/environments";
import { EnvironmentDialog } from "./EnvironmentDialog";
import { environment, HOST, OFFLINE } from "./testEnvironment";

const tell = (change: EnvironmentChange) =>
  act(() => bus.handlers.forEach((handler) => handler(change)));

const HOME: HostFolder = {
  path: "/home/me",
  parent: "/home",
  home: "/home/me",
  repository: false,
  folders: [{ name: "acme", repository: true }],
  files: [],
};
const ACME: HostFolder = { ...HOME, path: "/home/me/acme", parent: "/home/me", folders: [] };

const answer = (over: Partial<ConnectAnswer>): ConnectAnswer => ({
  environment: null,
  sshHost: null,
  failure: null,
  ...over,
});
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const press = (name: string | RegExp) => userEvent.click(button(name));

/** The dialog over the saved environments. */
async function show(saved: Environment[]) {
  api.listEnvironments.mockResolvedValue(saved);
  const onOpen = vi.fn();
  const onClose = vi.fn();
  render(<EnvironmentDialog onOpen={onOpen} onClose={onClose} />);
  await screen.findByText(saved.length > 0 ? saved[0].name : "Over SSH");
  return { onOpen, onClose };
}

beforeEach(() => {
  resetEnvironmentsForTest();
  resetLogBufferForTest();
  bus.handlers.clear();
  openUrl.mockReset().mockResolvedValue(undefined);
  for (const mock of Object.values(api)) mock.mockReset().mockResolvedValue(undefined);
  api.listLaptopSshHosts.mockResolvedValue([
    { id: "h1", label: "Build server", user: "me", host: "build.example.com" },
  ]);
  api.listSshConfigHosts.mockResolvedValue([
    { alias: "gpu", host: "gpu.example.com", user: "me", port: 2222, keyPath: "~/.ssh/gpu", jump: "", proxyCommand: "" },
    { alias: "inner", host: "10.0.0.5", user: "me", port: 22, keyPath: "", jump: "edge", proxyCommand: "" },
    {
      alias: "ssm",
      host: "i-0abc",
      user: "me",
      port: 22,
      keyPath: "",
      jump: "",
      proxyCommand: "aws ssm start-session --target %h",
    },
  ]);
  api.connectEnvironment.mockResolvedValue(
    answer({ failure: { code: "ssh_unreachable", message: "No answer.", fatal: false } }),
  );
  api.listEnvironmentFolder.mockImplementation(async (_id: string, path: string) =>
    path === "/home/me/acme" ? ACME : HOME,
  );
  api.resolveProjectAtPath.mockImplementation(async (path: string) => ({ name: "acme", path }));
});
afterEach(() => {
  cleanup();
  resetEnvironmentsForTest();
  resetLogBufferForTest();
});

describe("connect to a remote environment", () => {
  it("RNU-FR-ADDS, RNU-FR-STEP, RNU-FR-FRST, RNU-FR-KEEP, RNU-FR-BRWS: a new host, from its address to a project", async () => {
    const fresh = environment({ id: "e5", name: "gpu", host: { ...HOST, hasSettings: false } });
    let finish: (value: ConnectAnswer) => void = () => {};
    api.connectEnvironment
      .mockResolvedValueOnce(
        answer({
          sshHost: "h9",
          failure: { code: "host_key_unconfirmed", message: "x", fatal: true, fingerprint: "SHA256:k" },
        }),
      )
      .mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
    api.copySettingsToEnvironment.mockResolvedValue([{ name: "codex", reason: "not_found" }]);
    const { onOpen } = await show([]);

    await screen.findByRole("option", { name: "gpu" });
    await userEvent.selectOptions(screen.getByLabelText("SSH host"), "config:gpu");
    await press("Connect");
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      newHost: expect.objectContaining({
        label: "gpu",
        host: "gpu.example.com",
        port: 2222,
        user: "me",
        auth: "key_file",
        keyPath: "~/.ssh/gpu",
      }),
    });

    // The host is saved by the first try, so the second one names it.
    await screen.findByText("SHA256:k");
    await press("Confirm and connect");
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      sshHost: "h9",
      confirmedKey: "SHA256:k",
    });
    expect(screen.getByRole("status")).toHaveTextContent("Connecting to the host");
    // RNU-FR-YGYV: the address of the host opens only on an act of the author.
    const approval = "https://login.example.com/a/1f2";
    tell({ id: null, sshHost: "h9", step: "approve", approval });
    expect(screen.getByText(/asks you to approve this connection on login\.example\.com/)).toBeVisible();
    expect(openUrl).not.toHaveBeenCalled();
    openUrl.mockRejectedValueOnce(new Error("no browser"));
    await press("Open in browser");
    expect(openUrl).toHaveBeenCalledWith(approval);
    expect(await screen.findByText(`The browser did not open. Open this address yourself: ${approval}`)).toBeVisible();
    tell({ id: null, sshHost: "h9", step: "approve", approval: "file:///etc/passwd" });
    expect(screen.queryByRole("button", { name: "Open in browser" })).toBeNull();
    tell({ id: null, sshHost: "h9", step: "install", approval: null });
    expect(screen.getByRole("status")).toHaveTextContent("Installing the service");
    tell(fresh);
    await act(async () => finish(answer({ environment: fresh })));

    await userEvent.click(await screen.findByRole("checkbox", { name: /^Voice/ }));
    expect(screen.getByRole("radio", { name: /runs wait until one of your computers connects/ })).toBeChecked();
    await userEvent.click(
      screen.getByRole("radio", { name: /^Also on the host.*can read the secrets/ }),
    );
    await press("Copy and continue");
    expect(await screen.findByText(/Codex was copied, and its program is not on the host/)).toBeVisible();
    // The key goes to its place before a secret arrives.
    expect(api.setEnvironmentSecretMode).toHaveBeenCalledWith("e5", "kept");
    expect(api.setEnvironmentSecretMode.mock.invocationCallOrder[0]).toBeLessThan(
      api.copySettingsToEnvironment.mock.invocationCallOrder[0],
    );
    expect(api.copySettingsToEnvironment.mock.calls[0][1]).not.toContain("voice");
    await press("Continue");

    await userEvent.click(await screen.findByRole("button", { name: /acme.*Git repository/ }));
    await waitFor(() => expect(screen.getByLabelText("Folder on the host")).toHaveValue("/home/me/acme"));
    await press("Open this folder");
    await waitFor(() =>
      expect(onOpen).toHaveBeenCalledWith({ name: "acme", path: "remote://e5/home/me/acme" }),
    );
  });

  it("RNU-FR-YGYV: a saved host asks under its own name", async () => {
    api.connectEnvironment.mockImplementationOnce(() => new Promise(() => {}));
    await show([]);
    await waitFor(() => expect(screen.getByLabelText("SSH host")).toHaveValue("saved:h1"));
    await press("Connect");
    const approval = "https://login.example.com/a/1f2";
    tell({ id: null, sshHost: "h1", step: "approve", approval });
    expect(screen.getByRole("status")).toHaveTextContent("Build server asks you to approve");
    await press("Open in browser");
    // The button goes away with the approval, and the keyboard stays in the dialog.
    tell({ id: null, sshHost: "h1", step: "start", approval: null });
    expect(button("Cancel")).toHaveFocus();
  });

  it("RNU-FR-YGYV: an environment that was connected before asks too, and no other one", async () => {
    api.connectEnvironment.mockImplementationOnce(() => new Promise(() => {}));
    const known = environment(OFFLINE);
    const other = environment({ id: "e2", name: "Office Mac" });
    await show([known, other]);
    await press("Connect");
    const asks = { state: "reconnecting", step: "approve", transport: null } as const;
    tell({ ...other, ...asks, approval: "https://other.example.com/a" });
    expect(screen.queryByRole("button", { name: "Open in browser" })).toBeNull();
    tell({ ...known, ...asks, approval: "https://login.example.com/a/1f2" });
    expect(screen.getByRole("status")).toHaveTextContent("on login.example.com");
  });

  it("RNU-FR-ENTR: a connected environment opens its folders at once, and clones or creates there", async () => {
    api.cloneEnvironmentRepository.mockResolvedValue({ path: "/home/me/repo" });
    api.createEnvironmentFolder.mockResolvedValue({ path: "/home/me/new" });
    const { onOpen } = await show([environment(), environment({ id: "e2", name: "Office Mac", ...OFFLINE })]);
    expect(screen.getByText("Connected over SSH")).toBeVisible();
    expect(screen.getByText("Not connected")).toBeVisible();

    await press("Open…");
    await screen.findByRole("button", { name: /acme/ });
    expect(api.connectEnvironment).not.toHaveBeenCalled();
    await press("Clone a Git URL…");
    await userEvent.type(screen.getByLabelText("Git URL"), "https://example.com/repo.git{Enter}");
    await waitFor(() =>
      expect(onOpen).toHaveBeenCalledWith(
        expect.objectContaining({ path: "remote://b01d/home/me/repo" }),
      ),
    );
    expect(api.cloneEnvironmentRepository).toHaveBeenCalledWith(
      "b01d",
      "https://example.com/repo.git",
      "/home/me",
    );

    await press("New project…");
    await userEvent.type(screen.getByLabelText("Name of the new project"), "new{Enter}");
    await waitFor(() => expect(onOpen).toHaveBeenCalledTimes(2));
    expect(api.createEnvironmentFolder).toHaveBeenCalledWith("b01d", "/home/me", "new");
    expect(onOpen.mock.lastCall?.[0]).toMatchObject({ path: "remote://b01d/home/me/new" });
  });

  it("RNU-FR-STEP: a failure says why, and a cancel ends the try", async () => {
    const known = environment(OFFLINE);
    let late: (value: ConnectAnswer) => void = () => {};
    api.connectEnvironment
      .mockResolvedValueOnce(
        answer({
          environment: known,
          failure: { code: "ssh_unreachable", message: "The host does not answer.", fatal: false },
        }),
      )
      .mockImplementationOnce(() => new Promise((resolve) => (late = resolve)));
    const { onClose } = await show([known]);

    await press("Connect");
    expect(await screen.findByRole("alert")).toHaveTextContent("The host does not answer.");
    await press("Try again");
    await press("Cancel");
    expect(api.disconnectEnvironment).toHaveBeenCalledWith("b01d");
    // The answer of the ended try opens nothing.
    await act(async () => late(answer({ environment: environment() })));
    expect(screen.getByRole("dialog", { name: "Remote environments" })).toBeVisible();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("RNC-FR-UPDT: an older service that works can be replaced at once", async () => {
    const known = environment(OFFLINE);
    api.connectEnvironment
      .mockImplementationOnce(() => new Promise(() => {}))
      .mockResolvedValueOnce(answer({ environment: environment() }));
    await show([known]);
    await press("Connect");
    tell({
      ...known,
      state: "connecting",
      step: "update",
      failure: { code: "service_update_waits", message: "A run works there.", fatal: false },
    });
    expect(screen.getByRole("alert")).toHaveTextContent("A run works there.");
    await press("Update now");
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({ environment: "b01d", updateNow: true });
    expect(await screen.findByRole("button", { name: "Open this folder" })).toBeVisible();
  });

  it("RNC-FR-PAIR: a pairing code connects with no SSH host", async () => {
    api.pairEnvironment.mockResolvedValue(
      answer({
        failure: { code: "pairing_code_invalid", message: "This pairing code is not valid.", fatal: true },
      }),
    );
    await show([]);
    await userEvent.click(screen.getByRole("radio", { name: /^With a pairing code/ }));
    await userEvent.type(screen.getByLabelText("Pairing code"), "synthesis-pair-x");
    await press("Pair");
    expect(api.pairEnvironment).toHaveBeenLastCalledWith("synthesis-pair-x", null);
    expect(await screen.findByRole("alert")).toHaveTextContent("This pairing code is not valid.");
    await press("Back");
    await userEvent.click(screen.getByRole("radio", { name: /^With a pairing code/ }));
    await userEvent.type(screen.getByLabelText("Pairing code"), "synthesis-pair-y");
    await userEvent.type(screen.getByLabelText(/^Address of the host/), " vpn.example.com:80 ");
    await press("Pair");
    expect(api.pairEnvironment).toHaveBeenLastCalledWith("synthesis-pair-y", "vpn.example.com:80");
  });

  it("RNU-FR-WAPS: a computer of the tailnet fills the form", async () => {
    const computer = (name: string, change = {}) => ({
      name,
      address: `${name}.tail1.ts.net`,
      os: "linux",
      online: true,
      tailscaleSsh: false,
      ...change,
    });
    api.listTailscaleComputers.mockResolvedValue({
      state: "running",
      computers: [computer("tower", { tailscaleSsh: true }), computer("nas", { online: false })],
    });
    await show([]);
    expect(await screen.findByRole("option", { name: "nas (offline)" })).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("SSH host"), "tower");
    expect(screen.getByLabelText("Sign in with")).toHaveValue("tailscale");
    expect(screen.queryByLabelText(/^Passphrase/)).toBeNull();
    await userEvent.type(screen.getByLabelText("User"), "me");
    await press("Connect");
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      newHost: expect.objectContaining({
        label: "tower",
        host: "tower.tail1.ts.net",
        user: "me",
        auth: "tailscale",
        proxyCommand: null,
      }),
    });
  });

  it.each([
    ["stopped", /^Tailscale is not connected/],
    ["needs_sign_in", /^Tailscale needs a sign-in/],
    ["not_installed", null],
  ])("RNU-FR-WAPS: with Tailscale %s the form says what is missing", async (state, text) => {
    api.listTailscaleComputers.mockResolvedValue({ state, computers: [] });
    await show([]);
    await act(async () => {});
    if (text) expect(await screen.findByText(text)).toBeVisible();
    else expect(screen.queryByText(/Tailscale (is|needs)/)).toBeNull();
  });

  it("RNU-FR-ADDS: a host behind an unknown jump host names what is missing", async () => {
    await show([]);
    await screen.findByRole("option", { name: "inner" });
    await userEvent.selectOptions(screen.getByLabelText("SSH host"), "config:inner");
    expect(screen.getByRole("alert")).toHaveTextContent("This host is behind edge.");
    expect(button("Connect")).toBeDisabled();
  });

  it("RNC-FR-SSHA, CPV-FR-XSIM: a proxy command of the configuration shows before it runs", async () => {
    await show([]);
    await screen.findByRole("option", { name: "ssm" });
    await userEvent.selectOptions(screen.getByLabelText("SSH host"), "config:ssm");
    expect(screen.getByLabelText(/^Proxy command/)).toHaveValue("aws ssm start-session --target %h");
    expect(screen.getByLabelText(/^Jump host/)).toBeDisabled();
    expect(api.connectEnvironment).not.toHaveBeenCalled();
    await press("Connect");
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      newHost: expect.objectContaining({ proxyCommand: "aws ssm start-session --target %h" }),
    });
  });

  it("RNU-FR-LOCK: locked secrets that this computer cannot open are reset only after a question", async () => {
    await show([environment({ host: { ...HOST, locked: true } })]);
    await press("Open…");
    await press("Reset the secrets…");
    expect(api.resetEnvironmentSecrets).not.toHaveBeenCalled();
    await press("Delete the secrets");
    expect(api.resetEnvironmentSecrets).toHaveBeenCalledWith("b01d");
  });
});
