import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { EnvironmentChange } from "../../environmentEvents";
import type { ConnectAnswer, Environment, HostFolder, SettingsLeft } from "../../types";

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
  listRecentProjects: vi.fn(),
  listProjectsToClone: vi.fn(),
  environmentStatus: vi.fn(),
  installEnvironmentTools: vi.fn(),
  setEnvironmentSecretMode: vi.fn(),
  resetEnvironmentSecrets: vi.fn(),
  listCloudHosts: vi.fn(),
  suggestHostNeed: vi.fn(),
  findHostOffers: vi.fn(),
  createCloudHost: vi.fn(),
  deleteCloudHost: vi.fn(),
  listComputeKinds: vi.fn(),
  listComputeProviders: vi.fn(),
  onCloudHostsChanged: vi.fn(),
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

import { setWindowProjectId } from "../../api/invoke";
import { resetLogBufferForTest } from "../../logging";
import { resetCloudHostsForTest } from "../../state/cloudHosts";
import { resetEnvironmentsForTest } from "../../state/environments";
import { EnvironmentDialog } from "./EnvironmentDialog";
import { cloudHost, hostOffer, NEED } from "../../test/cloudHostFixtures";
import { computeKinds, hetznerProvider } from "../../test/computeFixtures";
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
const entry = (alias: string) => ({
  alias,
  host: `${alias}.example.com`,
  user: "",
  port: 22,
  keyPath: "",
  jump: "",
  proxyCommand: "",
});
const row = (name: RegExp) => screen.getByRole("radio", { name });
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const press = (name: string | RegExp) => userEvent.click(button(name));

/** The dialog over the saved environments. */
async function show(saved: Environment[]) {
  api.listEnvironments.mockResolvedValue(saved);
  const onOpen = vi.fn();
  const onClose = vi.fn();
  render(<EnvironmentDialog onOpen={onOpen} onClose={onClose} />);
  if (saved.length > 0) await screen.findByText(saved[0].name);
  else await screen.findByRole("radiogroup", { name: "Host" });
  return { onOpen, onClose };
}

beforeEach(() => {
  resetEnvironmentsForTest();
  resetCloudHostsForTest();
  resetLogBufferForTest();
  bus.handlers.clear();
  openUrl.mockReset().mockResolvedValue(undefined);
  for (const mock of Object.values(api)) mock.mockReset().mockResolvedValue(undefined);
  api.listLaptopSshHosts.mockResolvedValue([
    { id: "h1", label: "Build server", user: "me", host: "build.example.com" },
  ]);
  api.listSshConfigHosts.mockResolvedValue([entry("gpu"), entry("vault")]);
  api.connectEnvironment.mockResolvedValue(
    answer({ failure: { code: "ssh_unreachable", message: "No answer.", fatal: false } }),
  );
  api.listEnvironmentFolder.mockImplementation(async (_id: string, path: string) =>
    path === "/home/me/acme" ? ACME : HOME,
  );
  // With nothing to list, the project step starts with the folders.
  api.listRecentProjects.mockResolvedValue([]);
  api.listProjectsToClone.mockResolvedValue([]);
  api.environmentStatus.mockResolvedValue({ openProjects: [] });
  api.resolveProjectAtPath.mockImplementation(async (path: string) => ({ name: "acme", path }));
});
afterEach(() => {
  cleanup();
  setWindowProjectId(null);
  resetEnvironmentsForTest();
  resetLogBufferForTest();
});

describe("connect to a remote environment", () => {
  it("RNU-FR-ADDS, RNU-FR-WBQJ, RNU-FR-STEP, RNU-FR-TEKF, RNU-FR-FRST, RNU-FR-KEEP, RNU-FR-CKAT, RNU-FR-BRWS, RNU-FR-DVLH: a new host, from its row to the project of this window", async () => {
    const fresh = environment({ id: "e5", name: "gpu", host: { ...HOST, hasSettings: false } });
    let finish: (value: ConnectAnswer) => void = () => {};
    const key = (over: object) => ({
      code: "host_key_unconfirmed",
      message: "x",
      fatal: true,
      fingerprint: "SHA256:k",
      ...over,
    });
    api.connectEnvironment
      .mockResolvedValueOnce(
        answer({ sshHost: "h9", failure: key({ keyHost: { id: "h8", label: "edge" } }) }),
      )
      .mockResolvedValueOnce(
        answer({
          sshHost: "h9",
          failure: key({ keyHost: { id: "h9", label: "gpu" }, keyDiffers: true, fingerprint: "SHA256:g" }),
        }),
      )
      .mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
    let copied: (left: SettingsLeft[]) => void = () => {};
    api.copySettingsToEnvironment.mockImplementation(
      () => new Promise((resolve) => (copied = resolve)),
    );
    setWindowProjectId("/dev/acme");
    api.listProjectsToClone.mockResolvedValue([
      { name: "widgets", path: "/dev/widgets", url: "https://example.com/w.git", unpushed: 0, uncommitted: false },
      { name: "acme", path: "/dev/acme", url: "https://example.com/a.git", unpushed: 2, uncommitted: true },
    ]);
    api.cloneEnvironmentRepository.mockResolvedValue({ path: "/home/me/acme" });
    const { onOpen } = await show([]);

    await userEvent.click(row(/^gpu/));
    expect(screen.getByText(/Synthesis installs its service/)).toHaveTextContent(
      "in ~/.synthesis-host on the host, and copies the settings and the keys of this computer where the host has none.",
    );
    await press("Change…");
    await userEvent.click(screen.getByRole("checkbox", { name: /^Voice/ }));
    expect(row(/runs wait until one of your computers connects/)).toBeChecked();
    await userEvent.click(row(/^Also on the host.*can read the secrets/));
    expect(screen.getByText(/Synthesis installs its service/)).toHaveTextContent(
      /copies these settings and keys.*GitHub.*keeps the key of the secrets on the host too/,
    );
    await press("Connect");
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({ configHost: "gpu" });

    // The question names the host that the key is of, and the host is saved now.
    expect(await screen.findByText(/first connection to edge/)).toBeVisible();
    await press("Confirm and connect");
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      sshHost: "h9",
      confirmedKey: "SHA256:k",
      confirmedHost: "h8",
    });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Your known hosts file has another key for gpu.",
    );
    await press("Trust the new key");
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

    // The author chose before, so the copy is one more step and no question.
    expect(screen.getByRole("status")).toHaveTextContent("Copying your settings and keys");
    // The key goes to its place before a secret arrives.
    expect(api.setEnvironmentSecretMode).toHaveBeenCalledWith("e5", "kept");
    expect(api.setEnvironmentSecretMode.mock.invocationCallOrder[0]).toBeLessThan(
      api.copySettingsToEnvironment.mock.invocationCallOrder[0],
    );
    expect(api.copySettingsToEnvironment.mock.calls[0][1]).not.toContain("voice");
    await act(async () =>
      copied([
        { name: "codex", reason: "not_found" },
        { name: "docker", reason: "docker_not_found" },
      ]),
    );
    expect(screen.getByText(/Codex was copied, and its program is not on the host/)).toBeVisible();
    expect(button("Install on gpu")).toBeVisible();

    const own = within(await screen.findByRole("list", { name: "Projects on this computer" }));
    const [first, second] = own.getAllByRole("listitem");
    expect(first).toHaveTextContent(
      "acme2 commits are not pushed, and some changes are not committed. This does not go along.",
    );
    expect(second).toHaveTextContent("widgetshttps://example.com/w.git");
    await userEvent.click(within(first).getByRole("button"));
    expect(api.cloneEnvironmentRepository).toHaveBeenCalledWith("e5", "https://example.com/a.git");
    await waitFor(() =>
      expect(onOpen).toHaveBeenCalledWith({ name: "acme", path: "remote://e5/home/me/acme" }),
    );
  });

  it("RNU-FR-FRST: a host that has settings gets no copy, and one that has an environment shows no text about the installation", async () => {
    const known = environment({ ...OFFLINE, sshHost: "h1" });
    api.connectEnvironment.mockResolvedValueOnce(answer({ environment: environment({ id: "e5" }) }));
    await show([known]);
    await press("Add an environment…");
    expect(await screen.findByRole("radio", { name: /^Build server/ })).toBeChecked();
    expect(screen.queryByText(/Synthesis installs its service/)).toBeNull();
    await userEvent.click(row(/^gpu/));
    expect(screen.getByText(/Synthesis installs its service/)).toBeVisible();
    tell(environment({ id: "e5" }));
    await press("Connect");
    await waitFor(() => expect(api.environmentStatus).toHaveBeenCalledWith("e5"));
    expect(api.setEnvironmentSecretMode).not.toHaveBeenCalled();
    expect(api.copySettingsToEnvironment).not.toHaveBeenCalled();
  });

  it("RNU-FR-WBQJ, RNU-FR-ADDS: another host is one field, and its other values are options", async () => {
    await show([]);
    await press("Another host…");
    expect(button("Connect")).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Address of the host"), "me@tower:2222");
    await userEvent.type(screen.getByLabelText(/^Proxy command/), "nc %h %p");
    await press("Connect");
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      newHost: {
        label: "tower",
        host: "tower",
        port: 2222,
        user: "me",
        auth: "automatic",
        keyPath: "",
        jumpHostId: null,
        proxyCommand: "nc %h %p",
        secret: undefined,
        passphrase: undefined,
      },
    });
  });

  it("RNU-FR-OZVA: a refused user is corrected in place, and then a key asks for its passphrase", async () => {
    const vault = { id: "h9", label: "vault", host: "vault.example.com", port: 22, user: "me", auth: "automatic" };
    api.listLaptopSshHosts.mockResolvedValue([vault]);
    const refuse = (code: string, message: string) =>
      answer({ sshHost: "h9", failure: { code, message, fatal: true } });
    api.connectEnvironment
      .mockResolvedValueOnce(refuse("ssh_auth_failed", "vault refuses the user me."))
      .mockResolvedValueOnce(refuse("ssh_key_locked", "The key id_rsa needs its passphrase."));
    await show([]);
    await press("Connect");
    expect(await screen.findByRole("alert")).toHaveTextContent("vault refuses the user me.");
    const user = screen.getByLabelText("User on vault");
    expect(user).toHaveValue("me");
    await userEvent.clear(user);
    await userEvent.type(user, "root{Enter}");
    // The other values of the record stay.
    const changed = { id: "h9", label: "vault", host: "vault.example.com", auth: "automatic" };
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      sshHost: "h9",
      newHost: expect.objectContaining({ ...changed, user: "root" }),
    });
    expect(await screen.findByRole("alert")).toHaveTextContent("id_rsa needs its passphrase");
    expect(screen.queryByLabelText("Sign in with")).toBeNull();
    await userEvent.type(screen.getByLabelText("Passphrase of the key for vault"), "words");
    await press("Try again");
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      sshHost: "h9",
      newHost: expect.objectContaining({ ...changed, passphrase: "words" }),
    });
  });

  it("RNU-FR-OZVA, RNC-FR-VOKH: a jump host that refused is corrected on its own record, and then the first host goes on", async () => {
    const edge = { id: "h8", label: "edge", host: "edge.example.com", port: 22, user: "me", auth: "automatic", maxRuns: 3 };
    api.listLaptopSshHosts.mockResolvedValue([edge]);
    const failure = {
      code: "ssh_auth_failed",
      message: "The host refuses the user.",
      fatal: true,
      signInHost: { id: "h8", label: "edge" },
    };
    api.connectEnvironment
      .mockResolvedValueOnce(answer({ sshHost: "h9", failure }))
      .mockRejectedValueOnce("keychain_unavailable: The keychain is locked.");
    await show([]);
    await userEvent.click(row(/^gpu/));
    await press("Connect");
    const user = await screen.findByLabelText("User on edge");
    await userEvent.clear(user);
    await userEvent.type(user, "root{Enter}");
    // A sign-in that was not saved leaves the fields.
    expect(await screen.findByText("The keychain is locked.")).toBeVisible();
    await userEvent.clear(screen.getByLabelText("User on edge"));
    await userEvent.type(screen.getByLabelText("User on edge"), "admin{Enter}");
    await waitFor(() => expect(api.connectEnvironment).toHaveBeenCalledTimes(3));
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      sshHost: "h9",
      newHost: expect.objectContaining({ id: "h8", label: "edge", user: "admin", maxRuns: 3 }),
    });
  });

  it("RNU-FR-MGNX: an environment with no settings asks before the copy, also after a refusal, and a skip copies nothing", async () => {
    api.copySettingsToEnvironment.mockRejectedValue("disk_full: The disk is full.");
    await show([environment({ host: { ...HOST, hasSettings: false } })]);
    await press("Open…");
    expect(await screen.findByText(/has no settings yet/)).toBeVisible();
    expect(api.copySettingsToEnvironment).not.toHaveBeenCalled();
    await press("Copy and continue");
    expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
    await press("Skip");
    expect(await screen.findByRole("button", { name: "Open this folder" })).toBeVisible();
    expect(api.copySettingsToEnvironment).toHaveBeenCalledTimes(1);
  });

  it("RNU-FR-CKAT: Docker is installed with one press, and by hand where that is not possible", async () => {
    const left = [
      { name: "docker", reason: "docker_not_found" },
      { name: "local", reason: "this_computer" },
    ];
    api.copySettingsToEnvironment.mockResolvedValue(left);
    api.installEnvironmentTools
      .mockResolvedValueOnce({ state: "by_hand", command: "sudo apt-get install docker.io", left: [] })
      .mockResolvedValueOnce({ state: "installed", left: [] });
    await show([environment({ host: { ...HOST, hasSettings: false } })]);
    await press("Open…");
    await press("Copy and continue");
    // The step shows its last form when the projects are read, and there are none.
    await screen.findByRole("button", { name: "Open this folder" });
    expect(screen.getByText(/the rights of an administrator/)).toBeVisible();
    await press("Install on Build box");
    expect(api.installEnvironmentTools).toHaveBeenCalledWith("b01d", "docker", undefined);
    // CPV-FR-CLDC: the installation connects again, and the host can ask.
    tell(environment({ approval: "https://login.example.com/a/1f2" }));
    expect(button("Open in browser")).toBeVisible();
    tell(environment());
    expect(await screen.findByText("sudo apt-get install docker.io")).toBeVisible();
    await press("Check again");
    expect(await screen.findByText("Docker is on Build box now.")).toBeVisible();
    expect(screen.queryByText(/Docker was not found/)).toBeNull();
    // It does not hide what the installation cannot correct.
    expect(screen.getByText(/local was not copied/)).toBeVisible();
  });

  it("RNU-FR-YGYV: a saved host asks under its own name", async () => {
    api.connectEnvironment.mockImplementationOnce(() => new Promise(() => {}));
    await show([]);
    // The first row is selected, so that one press connects.
    expect(row(/^Build server/)).toBeChecked();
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

  it("RNU-FR-BRWS: the project step lists the recent and the open projects of this host alone", async () => {
    api.listRecentProjects.mockResolvedValue([
      { name: "acme", path: "remote://b01d/home/me/acme", lastOpenedAt: "" },
      { name: "other", path: "remote://e2/home/me/other", lastOpenedAt: "" },
      { name: "local", path: "/dev/local", lastOpenedAt: "" },
    ]);
    api.environmentStatus.mockResolvedValue({ openProjects: ["/home/me/acme", "/srv/tools"] });
    const { onOpen } = await show([environment()]);
    await press("Open…");
    const list = within(await screen.findByRole("list", { name: "Projects on Build box" }));
    expect(list.getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "acme/home/me/acmeOpen",
      "tools/srv/toolsOpen",
    ]);
    await press("Open acme");
    await waitFor(() =>
      expect(onOpen).toHaveBeenCalledWith({ name: "acme", path: "remote://b01d/home/me/acme" }),
    );
    expect(api.cloneEnvironmentRepository).not.toHaveBeenCalled();
    await press("Another folder…");
    expect(await screen.findByRole("button", { name: "Open this folder" })).toBeVisible();
  });

  it("RNU-FR-ENTR, RNU-FR-YSNW: with no project to list, a connected environment opens its folders at once, and clones or creates there", async () => {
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

  it.each([
    ["Back", () => press("Back")],
    ["Escape", () => userEvent.keyboard("{Escape}")],
    ["the close button", () => press("Close")],
  ])("RNU-FR-STEP: %s ends a try that waits for an update, and its answer opens nothing", async (_, leave) => {
    const known = environment(OFFLINE);
    let late: (value: ConnectAnswer) => void = () => {};
    api.connectEnvironment.mockImplementationOnce(() => new Promise((resolve) => (late = resolve)));
    await show([known]);
    await press("Connect");
    tell({
      ...known,
      state: "connecting",
      step: "update",
      failure: { code: "service_update_waits", message: "A run works there.", fatal: false },
    });
    await leave();
    expect(api.disconnectEnvironment).toHaveBeenCalledWith("b01d");
    await act(async () => late(answer({ environment: environment() })));
    expect(screen.getByRole("dialog", { name: "Remote environments" })).toBeVisible();
  });

  it("RNC-FR-PAIR: a pairing code connects with no SSH host", async () => {
    api.pairEnvironment.mockResolvedValue(
      answer({
        failure: { code: "pairing_code_invalid", message: "This pairing code is not valid.", fatal: true },
      }),
    );
    await show([]);
    await press("Pairing code…");
    await userEvent.type(screen.getByLabelText("Pairing code"), "synthesis-pair-x");
    await press("Pair");
    expect(api.pairEnvironment).toHaveBeenLastCalledWith("synthesis-pair-x", null);
    expect(await screen.findByRole("alert")).toHaveTextContent("This pairing code is not valid.");
    await press("Back");
    await press("Pairing code…");
    await userEvent.type(screen.getByLabelText("Pairing code"), "synthesis-pair-y");
    await userEvent.type(screen.getByLabelText(/^Address of the host/), " vpn.example.com:80 ");
    await press("Pair");
    expect(api.pairEnvironment).toHaveBeenLastCalledWith("synthesis-pair-y", "vpn.example.com:80");
  });

  it("RNU-FR-PUXI, RNU-FR-WAPS: a long list has a filter, and a computer of the tailnet signs in with Tailscale SSH", async () => {
    const computer = (name: string, change = {}) => ({
      name,
      address: `${name}.tail1.ts.net`,
      os: "linux",
      online: true,
      tailscaleSsh: false,
      ...change,
    });
    api.listSshConfigHosts.mockResolvedValue(["a", "b", "c", "d", "e", "f"].map(entry));
    api.listTailscaleComputers.mockResolvedValue({
      state: "running",
      computers: [computer("tower", { tailscaleSsh: true }), computer("nas", { online: false })],
    });
    await show([]);
    expect(await screen.findByRole("radio", { name: /^nas.*Offline$/ })).toBeInTheDocument();
    const filter = screen.getByRole("searchbox", { name: "Filter the hosts" });
    await userEvent.type(filter, "zebra");
    expect(button("Connect")).toBeDisabled();
    await userEvent.clear(filter);
    // The selection is always a row on screen, so Enter connects to it.
    await userEvent.type(filter, "tow{Enter}");
    expect(api.connectEnvironment).toHaveBeenLastCalledWith({
      newHost: expect.objectContaining({
        label: "tower",
        host: "tower.tail1.ts.net",
        user: "",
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
    await waitFor(() => expect(api.listTailscaleComputers).toHaveBeenCalled());
    await act(async () => {});
    if (text) expect(await screen.findByText(text)).toBeVisible();
    else expect(screen.queryByText(/Tailscale (is|needs)/)).toBeNull();
  });

  it("RNU-FR-LOCK: locked secrets that this computer cannot open are reset only after a question", async () => {
    await show([environment({ host: { ...HOST, locked: true } })]);
    await press("Open…");
    await press("Reset the secrets…");
    expect(api.resetEnvironmentSecrets).not.toHaveBeenCalled();
    await press("Delete the secrets");
    expect(api.resetEnvironmentSecrets).toHaveBeenCalledWith("b01d");
  });

  it("RNU-FR-QILF: a new VM gets the settings, and then the author chooses a project on it", async () => {
    api.suggestHostNeed.mockResolvedValue({ need: NEED, source: "laptop" });
    api.listComputeKinds.mockResolvedValue(computeKinds());
    api.listComputeProviders.mockResolvedValue([hetznerProvider()]);
    api.findHostOffers.mockResolvedValue([
      { providerId: "cp-hz", label: "Cloud", offers: [hostOffer()] },
    ]);
    api.createCloudHost.mockImplementation(async () => {
      tell(environment({ id: "c10d", name: "box" }));
      return { host: cloudHost(), environment: "c10d" };
    });
    api.copySettingsToEnvironment.mockResolvedValue([]);
    await show([]);
    await userEvent.click(row(/^New VM/));
    const name = screen.getByLabelText("Name");
    await userEvent.clear(name);
    await userEvent.type(name, "box");
    await userEvent.click(await screen.findByRole("button", { name: "Create VM, EUR 0.0360/h" }));
    expect(api.createCloudHost).toHaveBeenCalledWith("cp-hz", hostOffer(), "box", NEED, null);
    expect(await screen.findByRole("dialog", { name: "Open a project on box" })).toBeVisible();
    expect(api.copySettingsToEnvironment).toHaveBeenCalledWith("c10d", expect.any(Array));
    expect(api.connectEnvironment).not.toHaveBeenCalled();
  });

  it("RNU-FR-QILF, MPU-FR-LRGE: a cancel while the settings go to a new VM deletes it, and a refusal keeps it in sight", async () => {
    api.suggestHostNeed.mockResolvedValue({ need: NEED, source: "laptop" });
    api.listComputeKinds.mockResolvedValue(computeKinds());
    api.listComputeProviders.mockResolvedValue([hetznerProvider()]);
    api.findHostOffers.mockResolvedValue([
      { providerId: "cp-hz", label: "Cloud", offers: [hostOffer()] },
    ]);
    api.createCloudHost.mockResolvedValue({ host: cloudHost(), environment: "c10d" });
    api.copySettingsToEnvironment.mockReturnValue(new Promise(() => {}));
    api.deleteCloudHost.mockRejectedValueOnce("login_required: Sign in first.");
    await show([]);
    await userEvent.click(row(/^New VM/));
    await userEvent.click(await screen.findByRole("button", { name: /^Create VM,/ }));
    // One surface shows the steps, and it has one way out.
    const cancel = await screen.findByRole("button", { name: /Cancel/ });
    expect(cancel).toHaveTextContent("Cancel and delete the VM");
    await userEvent.click(cancel);
    expect(await screen.findByText("Sign in first.")).toBeVisible();
    await press("Delete the VM");
    await waitFor(() => expect(api.deleteCloudHost).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByText(/The VM stays/)).toBeNull());
  });
});
