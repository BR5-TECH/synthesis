import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { ComputeSettings, type ProviderEditRequest } from "./ComputeSettings";
import { resetLogBufferForTest } from "../../logging";
import {
  awsProvider,
  computeKinds,
  computeMachine,
  computeProvider,
  hetznerProvider,
  serverType,
} from "../../test/computeFixtures";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
type Handler = (event: { payload: unknown }) => void;
const listeners = vi.hoisted(() => new Map<string, Set<unknown>>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: unknown) => {
    const known = listeners.get(name) ?? new Set();
    listeners.set(name, known.add(handler));
    return Promise.resolve(() => known.delete(handler));
  },
}));
const openUrl = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

/** What each command answers. A command with no answer is rejected. */
let answers: Record<string, (args: Record<string, unknown>) => unknown>;
const calls = (command: string) =>
  invokeMock.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

afterEach(cleanup);

beforeEach(() => {
  resetLogBufferForTest();
  listeners.clear();
  openUrl.mockReset().mockResolvedValue(undefined);
  answers = {
    append_log_records: () => undefined,
    list_compute_kinds: () => computeKinds(),
    list_compute_providers: () => [computeProvider(), hetznerProvider()],
    list_compute_machines: () => [
      computeMachine({
        checkedAtMs: Date.now(),
        createdAtMs: Date.now() - 61 * 60_000,
        hourly: 0.25,
        expiresAtMs: Date.now() + 2 * 3_600_000,
      }),
    ],
    list_orphan_machines: () => [
      {
        providerId: "cp-hz",
        providerLabel: "Cloud",
        vendorId: "99",
        name: "synthesis-old",
        address: null,
        createdAt: null,
        owner: "other",
      },
    ],
    list_compute_server_types: () => [],
  };
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string, args: Record<string, unknown>) =>
    answers[command]
      ? Promise.resolve(answers[command](args))
      : Promise.reject(new Error(`unexpected command ${command}`)),
  );
});

const card = (name: string) => screen.findByRole("listitem", { name });

describe("Global settings, Compute", () => {
  it("RXU-FR-SECT, RXU-FR-MACH, RXU-FR-ORPH, RXU-FR-WARN, RXU-FR-CONS: shows the providers, the VMs and the VMs with no record", async () => {
    const user = userEvent.setup();
    answers.destroy_compute_machine = () => undefined;
    answers.destroy_orphan_machine = () => undefined;
    render(<ComputeSettings />);

    expect(await card("Build server")).toHaveTextContent("agent@build.example.com:22");
    expect(await card("Cloud")).toHaveTextContent("Hetzner bills a server that is powered off");
    expect(screen.getByText(/Microsandbox and the local isolation settings/)).toBeVisible();
    const machine = await screen.findByRole("listitem", { name: "vm-1" });
    expect(machine).toHaveTextContent(/ends in (2 h 0 min|1 h 59 min) \(maximum lifetime\)/);
    expect(machine).toHaveTextContent("Cloud · cx33 · acme · Feature");
    expect(machine).toHaveTextContent(/Idle, checked at \d/);
    expect(machine).toHaveTextContent("EUR 0.25/h, EUR 0.50 so far");
    expect(screen.getByText(/Another installation of the application made this VM/)).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Destroy vm-1" }));
    expect(calls("destroy_compute_machine")).toEqual([]);
    expect(within(machine).getByText("Nothing is lost.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Confirm destroy vm-1" }));
    await user.click(screen.getByRole("button", { name: "Destroy synthesis-old" }));
    await user.click(screen.getByRole("button", { name: "Confirm destroy synthesis-old" }));
    await waitFor(() =>
      expect(calls("destroy_orphan_machine")).toEqual([{ providerId: "cp-hz", vendorId: "99" }]),
    );
    expect(calls("destroy_compute_machine")).toEqual([{ id: "vm-1" }]);
  });

  it("RXU-FR-TEST, RXU-FR-SPND, RXU-FR-XJOD, RXU-FR-PEMA, RXU-FR-FYIR: confirms the host key of an SSH host, installs its tools, and confirms the spend of a Hetzner provider", async () => {
    const user = userEvent.setup();
    let confirmed = false;
    answers.test_compute_provider = ({ id }) => {
      if (id === "cp-hz") {
        return {
          fingerprint: null,
          confirmed: false,
          system: null,
          missing: [],
          price: { hourly: 0.012, currency: "EUR" },
          architecture: "amd64",
          extraCost: true,
        };
      }
      return confirmed
        ? {
            fingerprint: "SHA256:abc",
            confirmed: true,
            system: "Linux 6.8",
            missing: ["docker"],
            price: null,
            install: { possible: true, command: "x" },
          }
        : { fingerprint: "SHA256:abc", confirmed: false, system: null, missing: [], price: null };
    };
    answers.confirm_compute_host_key = () => {
      confirmed = true;
      return computeProvider();
    };
    answers.confirm_compute_spend = () => hetznerProvider();
    render(<ComputeSettings />);

    const ssh = within(await card("Build server"));
    await user.click(ssh.getByRole("button", { name: "Test connection" }));
    await user.click(await ssh.findByRole("button", { name: "Confirm this host key" }));
    answers.install_host_tools = () => ({
      fingerprint: "SHA256:abc",
      confirmed: true,
      system: "Linux 6.8",
      missing: [],
      price: null,
    });
    await user.click(await ssh.findByRole("button", { name: "Install on Build server" }));
    expect(await ssh.findByText(/The runs that stopped there continue by themselves/)).toBeVisible();
    expect(calls("install_host_tools")).toEqual([{ id: "cp-ssh" }]);
    expect(calls("confirm_compute_host_key")).toEqual([
      { id: "cp-ssh", fingerprint: "SHA256:abc" },
    ]);

    // The form takes the place of the card, so each query finds the card again.
    const cloud = async () => within(await card("Cloud"));
    const hetzner = await cloud();
    await user.click(hetzner.getByRole("button", { name: "Test connection" }));
    const price = await hetzner.findByText(/One VM costs EUR 0\.0120\/h/);
    expect(price).toHaveTextContent("has the architecture amd64");
    expect(price).toHaveTextContent("The vendor can bill more");
    expect(price).toHaveTextContent(
      "A VM ends when the pull request of its run is merged, after 30 minutes with no turn, and after 480 minutes at most.",
    );
    expect(hetzner.getByRole("button", { name: "Test connection" })).toHaveFocus();

    // A price of the earlier settings cannot be confirmed.
    const changed = hetznerProvider({ serverType: "cx43" });
    answers.save_compute_provider = () => changed;
    answers.list_compute_providers = () => [computeProvider(), changed];
    await user.click(hetzner.getByRole("button", { name: "Edit" }));
    expect(screen.getByRole("textbox", { name: "Label" })).toHaveFocus();
    // The stored token gives the list of the server types.
    expect(calls("list_compute_server_types")).toEqual([
      { kind: "hetzner", id: "cp-hz", secret: null, location: "fsn1" },
    ]);
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(async () =>
      expect((await cloud()).getByRole("button", { name: "Edit" })).toHaveFocus(),
    );
    const use = { name: "Use Cloud at EUR 0.0120/h" };
    expect((await cloud()).queryByRole("button", use)).not.toBeInTheDocument();
    await user.click((await cloud()).getByRole("button", { name: "Test connection" }));
    await user.click(await (await cloud()).findByRole("button", use));
    await waitFor(() =>
      expect(calls("confirm_compute_spend")).toEqual([
        { id: "cp-hz", price: { hourly: 0.012, currency: "EUR" } },
      ]),
    );
  });

  it("RXU-FR-TEST, CPV-FR-CLDC: a test shows where to approve it, and only for its own host", async () => {
    const user = userEvent.setup();
    let finish: (value: unknown) => void = () => {};
    answers.test_compute_provider = () => new Promise((resolve) => (finish = resolve));
    render(<ComputeSettings />);
    const ssh = within(await card("Build server"));
    await user.click(ssh.getByRole("button", { name: "Test connection" }));
    await waitFor(() => expect(listeners.get("compute-approval-changed")?.size).toBe(1));
    const tell = (providerId: string, address: string | null) =>
      act(() =>
        listeners
          .get("compute-approval-changed")
          ?.forEach((handler) => (handler as Handler)({ payload: { providerId, address } })),
      );
    const address = "https://login.example.com/a/1f2";
    tell("cp-other", address);
    expect(ssh.queryByRole("button", { name: "Open in browser" })).toBeNull();
    tell("cp-ssh", address);
    await user.click(ssh.getByRole("button", { name: "Open in browser" }));
    expect(openUrl).toHaveBeenCalledWith(address);
    finish({ fingerprint: "SHA256:abc", confirmed: true, system: "Linux 6.8", missing: [], price: null });
    expect(await ssh.findByText(/Connected to Linux 6\.8/)).toBeVisible();
    expect(ssh.queryByRole("button", { name: "Open in browser" })).toBeNull();
  });

  it("RXU-FR-FORM, RXU-FR-SECR: an edit with an empty secret keeps the stored one, and a refusal shows", async () => {
    const user = userEvent.setup();
    // A way that the edit does not touch stays (CPV-FR-JXME).
    answers.list_compute_providers = () => [computeProvider({ proxyCommand: "nc %h %p" })];
    answers.save_compute_provider = () =>
      Promise.reject(new Error("provider_invalid: Give a host and a user."));
    render(<ComputeSettings />);

    const ssh = within(await card("Build server"));
    await user.click(ssh.getByRole("button", { name: "Edit" }));
    const form = within(screen.getByRole("form", { name: "Edit SSH host" }));
    expect(form.getByLabelText("Private key")).toHaveAttribute(
      "placeholder",
      "Stored: ••••ab12. Leave empty to keep it.",
    );
    // The limits of a VM mean nothing for a host of the author.
    expect(form.queryByLabelText(/Idle timeout|Maximum/)).not.toBeInTheDocument();
    await user.type(form.getByLabelText(/^Runs at one time/), "4");
    await user.click(form.getByRole("button", { name: "Save" }));

    expect(await form.findByRole("alert")).toHaveTextContent("Give a host and a user.");
    const [{ provider }] = calls("save_compute_provider") as [{ provider: object }];
    expect(provider).toMatchObject({ id: "cp-ssh", host: "build.example.com", maxRuns: 4 });
    expect(provider).toMatchObject({ proxyCommand: "nc %h %p", jumpHostId: null });
    expect(provider).toMatchObject({ secret: undefined, passphrase: undefined });
  });

  it("RXU-FR-FORM, CPV-FR-XSIM: the author can leave a jump host that is gone", async () => {
    const user = userEvent.setup();
    answers.list_compute_providers = () => [
      computeProvider({ jumpHostId: "cp-gone" }),
      computeProvider({ id: "cp-edge", label: "Edge" }),
    ];
    render(<ComputeSettings />);
    await user.click(within(await card("Build server")).getByRole("button", { name: "Edit" }));
    const jump = screen.getByLabelText(/^Jump host/);
    const proxy = screen.getByLabelText(/^Proxy command/);
    expect(jump).toHaveDisplayValue("Removed host");
    expect(proxy).toBeDisabled();
    await user.selectOptions(jump, "None");
    expect(proxy).toBeEnabled();
    await user.type(proxy, "nc");
    expect(jump).toBeDisabled();
    await user.clear(proxy);
    expect(jump).toBeEnabled();
  });

  it("RXU-FR-FDEF, RXU-FR-VYZV: a VM that the vendor does not delete says why and can be forgotten, and a check shows the new state", async () => {
    const user = userEvent.setup();
    let machine = computeMachine({
      state: "ending",
      endsBy: "author",
      endFailure: "token_rejected",
      forgettable: true,
    });
    answers.list_compute_machines = () => [machine];
    answers.check_compute_machines = () => {
      machine = { ...machine, state: "unreachable" };
      return [machine];
    };
    answers.forget_compute_machine = () => undefined;
    render(<ComputeSettings />);

    const row = within(await screen.findByRole("listitem", { name: "vm-1" }));
    expect(row.getByRole("alert")).toHaveTextContent("the vendor rejects the credentials");

    await user.click(screen.getByRole("button", { name: "Check now" }));
    expect(await row.findByText(/Does not answer/)).toBeVisible();

    await user.click(row.getByRole("button", { name: "Remove the record of vm-1" }));
    expect(row.getByText(/can still exist and cost money/)).toBeVisible();
    expect(calls("forget_compute_machine")).toEqual([]);
    await user.click(row.getByRole("button", { name: "Confirm removal of the record of vm-1" }));
    await waitFor(() => expect(calls("forget_compute_machine")).toEqual([{ id: "vm-1" }]));
  });

  it("RXU-FR-FORM, RXU-FR-CZUL, RXU-FR-MKQW, RXU-FR-PKDG, RXU-FR-KZOI, RXU-FR-RSQP: the form of a Hetzner provider lists the locations and the server types, and saves the end choice", async () => {
    const user = userEvent.setup();
    const elsewhere = [
      { name: "fsn1", hourly: 0.02, offered: false },
      { name: "nbg1", hourly: 0.02, offered: true },
    ];
    answers.list_compute_server_types = () => [
      serverType("cx33", { diskGb: 80, cpu: "shared" }),
      serverType("cx43", { locations: elsewhere }),
      serverType("cax21", { architecture: "arm64" }),
    ];
    answers.save_compute_provider = () => hetznerProvider();
    render(<ComputeSettings />);

    await user.click(within(await card("Cloud")).getByRole("button", { name: "Edit" }));
    const form = within(await screen.findByRole("form", { name: "Edit Hetzner provider" }));
    const types = within(await form.findByRole("radiogroup", { name: "Server types" }));
    expect(
      types.getByRole("radio", {
        name: "cx33, 4 shared processors, 8 GB of memory, 80 GB disk, amd64, EUR 0.0120/h",
      }),
    ).toBeChecked();
    expect(types.getByRole("radio", { name: /^cx43.*Only in nbg1$/ })).toBeDisabled();
    expect(
      within(form.getByLabelText("Location"))
        .getAllByRole("option")
        .map((option) => option.textContent),
    ).toEqual(["Falkenstein (fsn1)", "Nuremberg (nbg1)"]);
    // Its server types fix the disk.
    expect(form.queryByRole("spinbutton", { name: /Disk/ })).not.toBeInTheDocument();

    await user.selectOptions(form.getByRole("combobox", { name: "Architecture" }), "arm64");
    // The chosen type stays in the list.
    expect(types.getAllByRole("radio").map((row) => row.getAttribute("aria-label"))).toEqual([
      expect.stringMatching(/^cx33/),
      expect.stringMatching(/^cax21/),
    ]);
    await user.click(types.getByRole("radio", { name: /^cax21/ }));
    expect(form.getByRole("textbox", { name: "Server type" })).toHaveValue("cax21");
    const when = form.getByRole("combobox", { name: "Destroy the VM" });
    expect(when).toHaveDisplayValue("When the pull request is merged");
    expect(when).toHaveAccessibleDescription(/apply with each choice/);
    await user.selectOptions(when, "When the work of the run is done");
    await user.click(form.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(calls("save_compute_provider")).toHaveLength(1));
    const [{ provider }] = calls("save_compute_provider") as [{ provider: object }];
    expect(provider).toMatchObject({ serverType: "cax21", destroyWhen: "work_done" });
  });

  it("RXU-FR-SECT, RXU-FR-XJOD: the section starts the add flow, and a request opens the form of a provider one time", async () => {
    const user = userEvent.setup();
    const Window = () => {
      const [request, setRequest] = useState<ProviderEditRequest | null>({ providerId: "cp-hz", nonce: 1 });
      return <ComputeSettings editRequest={request} onEditRequestHandled={() => setRequest(null)} />;
    };
    render(<Window />);
    expect(await screen.findByRole("form", { name: "Edit Hetzner provider" })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Add a machine…" }));
    expect(screen.queryByRole("form")).toBeNull();
    const flow = within(screen.getByRole("region", { name: "Add a machine" }));
    expect(await flow.findByRole("button", { name: "Choose Hetzner" })).toBeVisible();
    await user.click(flow.getByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("button", { name: "Add a machine…" })).toHaveFocus();
  });

  const signedIn = {
    signInId: "s1",
    accounts: [
      { id: "111111111111", name: "Build" },
      { id: "222222222222", name: "Production" },
    ],
  };

  it("RXU-FR-BNKL, RXU-FR-EWSH, RXU-FR-PKDG, RXU-FR-RSQP, RXU-FR-KOFD: the form of an AWS provider signs in again, chooses another account and role, and lists the types of its region", async () => {
    const user = userEvent.setup();
    let approve: (value: unknown) => void = () => {};
    answers.start_compute_sign_in = () => new Promise((resolve) => (approve = resolve));
    answers.list_compute_roles = ({ accountId }) =>
      accountId === "222222222222" ? ["Operator", "Reader"] : ["Admin"];
    answers.list_compute_server_types = ({ location }) =>
      ["m8g.large", "m7i-flex.xlarge"].map((name) =>
        serverType(name, {
          currency: "USD",
          locations: [{ name: String(location), hourly: 0.25, offered: true }],
        }),
      );
    answers.save_compute_provider = () => awsProvider();
    answers.list_compute_providers = () => [awsProvider()];
    render(<ComputeSettings />);

    await user.click(within(await card("Amazon")).getByRole("button", { name: "Edit" }));
    const form = within(await screen.findByRole("form", { name: "Edit AWS provider" }));
    await user.click(form.getByRole("button", { name: "Sign in again" }));
    expect(form.getByText("Approve the sign-in in your browser.")).toBeVisible();
    expect(calls("start_compute_sign_in")).toEqual([
      { startUrl: "https://acme.awsapps.com/start", region: "us-east-1" },
    ]);
    approve(signedIn);

    await user.selectOptions(await form.findByLabelText("Account"), "Production (222222222222)");
    await form.findByRole("option", { name: "Operator" });
    expect(form.getByRole("button", { name: "Save" })).toBeDisabled();
    await user.selectOptions(form.getByLabelText("Role"), "Operator");
    expect(await form.findByRole("radio", { name: /^m7i-flex.xlarge.*USD 0.25\/h/ })).toBeChecked();
    expect(form.getByText(/The prices are without the disk/)).toBeVisible();

    const region = form.getByLabelText("AWS region");
    expect(region).toHaveAttribute("list");
    await user.clear(region);
    await user.type(region, "eu-west-1");
    // A part of a region is no region, so it asks for nothing.
    await waitFor(() => {
      const asked = calls("list_compute_server_types").map((args) => args.location);
      expect([...new Set(asked)]).toEqual(["us-east-1", "eu-west-1"]);
    });
    expect(calls("list_compute_roles").slice(-1)).toEqual([
      { signInId: "s1", accountId: "222222222222" },
    ]);
    expect(calls("list_compute_server_types").slice(-1)[0]).toMatchObject({
      kind: "aws",
      id: "cp-aws",
      signInId: "s1",
      aws: { accountId: "222222222222", roleName: "Operator" },
    });
    const name = form.getByRole("textbox", { name: "Server type" });
    await user.clear(name);
    await user.type(name, "g6.16xlarge");
    const iops = form.getByRole("spinbutton", { name: /Disk IOPS/ });
    await user.type(iops, "6000");
    await user.clear(iops);
    expect(iops).toHaveAttribute("placeholder", "Base speed, 3000");
    const throughput = /^Disk throughput, MiB\/s \(125 to 2000\)/;
    await user.type(form.getByRole("spinbutton", { name: throughput }), "500");
    const disk = form.getByRole("spinbutton", { name: "Disk (20 to 65536 GB)" });
    await user.clear(disk);
    await user.type(disk, "200");
    await user.click(form.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(calls("save_compute_provider")).toHaveLength(1));
    const [{ provider }] = calls("save_compute_provider") as [{ provider: object }];
    expect(provider).toMatchObject({
      kind: "aws",
      signInId: "s1",
      location: "eu-west-1",
      serverType: "g6.16xlarge",
      disk: { gb: 200, iops: null, throughputMib: 500 },
      image: "ubuntu-24.04",
      aws: { accountId: "222222222222", accountName: "Production", roleName: "Operator" },
    });
  });

  it("RXU-FR-EWSH: a failed sign-in says why, and a closed form leaves none that waits", async () => {
    const user = userEvent.setup();
    let refuse: (reason: unknown) => void = () => {};
    answers.list_compute_providers = () => [awsProvider()];
    answers.start_compute_sign_in = () => new Promise((_, reject) => (refuse = reject));
    answers.cancel_compute_sign_in = () => refuse("cancelled: The sign-in was cancelled.");
    render(<ComputeSettings />);
    await user.click(within(await card("Amazon")).getByRole("button", { name: "Edit" }));
    const form = within(await screen.findByRole("form", { name: "Edit AWS provider" }));

    const start = form.getByRole("button", { name: "Sign in again" });
    await user.click(start);
    refuse("provider_invalid: Check the start URL.");
    expect(await form.findByRole("alert")).toHaveTextContent("Check the start URL.");

    await user.click(start);
    await user.click(form.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(calls("cancel_compute_sign_in")).toHaveLength(1));
  });

  it("RXU-FR-GEYG, RXU-FR-WARN, RXU-FR-WETN, RXU-FR-FDEF: an AWS provider signs in again with its settings, and its VM shows what AWS bills", async () => {
    const user = userEvent.setup();
    // No value is the one that a new form starts with.
    const settings = {
      serverType: "m8g.large",
      disk: { gb: 200, iops: 6000 },
      location: "eu-west-1",
      image: "ami-7",
      destroyWhen: "work_done" as const,
      idleTimeoutMinutes: 45,
      maxLifetimeMinutes: 90,
      maxMachines: 3,
      aws: { ...awsProvider().aws!, ssoRegion: "eu-north-1", subnetId: "subnet-1" },
    };
    let provider = awsProvider({ loginRequired: true, ...settings });
    answers.list_compute_providers = () => [provider];
    answers.list_compute_machines = () => [
      computeMachine({
        state: "powered_off",
        billing: { poweredOff: "disk_only", step: "second" },
        hourly: 0.2,
        currency: "USD",
        createdAtMs: Date.now() - 90 * 60_000,
        endFailure: "login_required",
        forgettable: true,
      }),
    ];
    answers.start_compute_sign_in = () => signedIn;
    answers.save_compute_provider = () => (provider = awsProvider(settings));
    render(<ComputeSettings />);

    const row = await card("Amazon");
    expect(row).toHaveTextContent("account Build (111111111111) · role Admin");
    expect(row).toHaveTextContent("AWS bills only the disk of a VM that is powered off");
    expect(row).toHaveTextContent("only to the public address of the computer that holds the project");
    const machine = await screen.findByRole("listitem", { name: "vm-1" });
    expect(machine).toHaveTextContent("Powered off, and only its disk is billed");
    expect(machine).toHaveTextContent("USD 0.20/h, USD 0.30 so far");
    expect(within(machine).getByRole("alert")).toHaveTextContent("Sign in again on the provider");
    expect(within(machine).getByRole("button", { name: /Remove the record/ })).toBeVisible();

    await user.click(within(row).getByRole("button", { name: "Sign in again" }));
    await waitFor(() =>
      expect(within(row).queryByRole("button", { name: "Sign in again" })).not.toBeInTheDocument(),
    );
    const [saved] = calls("save_compute_provider") as [{ provider: object }];
    expect(saved.provider).toMatchObject({
      id: "cp-aws",
      signInId: "s1",
      ...settings,
    });
    expect(calls("start_compute_sign_in")).toEqual([
      { startUrl: "https://acme.awsapps.com/start", region: "eu-north-1" },
    ]);
    expect(within(row).getByRole("button", { name: "Test connection" })).toHaveFocus();
  });
});
