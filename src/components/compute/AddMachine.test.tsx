import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { AddMachine } from "./AddMachine";
import { TOKEN_DELAY_MS } from "./useServerTypes";
import { QUOTE_DELAY_MS } from "./useQuote";
import { resetInvokeOrderForTest } from "../../api/invoke";
import { resetLogBufferForTest } from "../../logging";
import {
  awsProvider,
  computeKinds,
  computeProvider,
  executorPoolState,
  executorView,
  hetznerProvider,
  serverType,
  sshExecutor,
} from "../../test/computeFixtures";
import type { ExecutorPoolState } from "../../types/compute";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
const openUrl = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

/** What each command answers. A command with no answer is rejected. */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
let answers: Record<string, (args: any) => unknown>;
const calls = (command: string) =>
  invokeMock.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
const button = (name: string | RegExp) => screen.getByRole("button", { name });

let user: ReturnType<typeof userEvent.setup>;
const onAdded = vi.fn();
const show = async (kind: string, project = false) => {
  render(<AddMachine project={project} onAdded={onAdded} onCancel={() => {}} />);
  await user.click(await screen.findByRole("button", { name: `Choose ${kind}` }));
};

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  resetLogBufferForTest();
  resetInvokeOrderForTest();
  onAdded.mockReset();
  openUrl.mockReset().mockResolvedValue(undefined);
  answers = {
    append_log_records: () => undefined,
    list_compute_kinds: () => computeKinds(),
    list_compute_providers: () => [computeProvider({ hostFingerprint: "SHA256:old" })],
    list_host_sources: () => ({
      config: [
        { alias: "gpu", host: "gpu.example.com", user: "", port: 22, keyPath: "", jump: "", proxyCommand: "" },
      ],
      tailscale: { state: "not_installed", computers: [] },
    }),
    list_aws_sign_ins: () => [],
    load_executor_pool: () => executorPoolState([executorView(), sshExecutor()]),
    save_executor_pool: ({ pool }) => ({ ...executorPoolState(), pool }),
  };
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string, args: unknown) => {
    const answer = answers[command];
    if (!answer) return Promise.reject(new Error(`unexpected command ${command}`));
    return Promise.resolve().then(() => answer(args));
  });
});

const place = (name: string, hourly: number, offered: boolean) => ({ name, hourly, offered });

describe("Add a machine", () => {
  it("RXU-FR-ACQN, RXU-FR-YEKR, RXU-FR-IBMG, RXU-FR-OJCY, RXU-FR-SGQE, RXU-FR-CZUL: a pasted token of Hetzner gives one card, and its button saves, confirms the price, and adds it to the pool", async () => {
    answers.list_compute_server_types = ({ secret }) => {
      if (secret === "bad") throw new Error("token_rejected: Hetzner rejects this token.");
      return [
        serverType("cx33", { locations: [place("fsn1", 0.01, false), place("nbg1", 0.01, true)] }),
        serverType("cx43", { cores: 8, memoryGb: 16, locations: [place("fsn1", 0.02, true)] }),
      ];
    };
    const quotes: ((hourly: number) => void)[] = [];
    answers.quote_compute_provider = () =>
      new Promise((resolve) =>
        quotes.push((hourly) =>
          resolve({ price: { hourly, currency: "EUR" }, extraCost: false, terms: `t${hourly}` }),
        ),
      );
    answers.save_compute_provider = () => hetznerProvider();
    await show("Hetzner", true);

    await user.click(button("Open the Hetzner console"));
    expect(openUrl).toHaveBeenCalledWith("https://console.hetzner.cloud/projects");
    const token = screen.getByLabelText("API token");
    await user.type(token, "bad");
    // The typing rests before anything goes to the vendor.
    expect(calls("list_compute_server_types")).toEqual([]);
    act(() => vi.advanceTimersByTime(TOKEN_DELAY_MS));
    expect(await screen.findByRole("alert")).toHaveTextContent("Hetzner rejects this token.");
    expect(screen.queryByRole("region", { name: /^Virtual machines/ })).toBeNull();
    await user.clear(token);
    await user.click(token);
    await user.paste("good");
    act(() => vi.advanceTimersByTime(TOKEN_DELAY_MS));

    const card = within(await screen.findByRole("region", { name: "Virtual machines of Hetzner" }));
    expect(calls("list_compute_server_types").map(({ secret }) => secret)).toEqual(["bad", "good"]);
    expect(card.getByText("cx43 · 8 processors · 16 GB · Falkenstein")).toBeVisible();
    expect(card.getByText("Falkenstein does not offer cx33, so this uses cx43.")).toBeVisible();
    expect(
      card.getByText("Ends when the pull request is merged, after 30 min with no turn, and after 8 h at most."),
    ).toBeVisible();
    await waitFor(() => expect(quotes).toHaveLength(1));
    expect(button("Use Hetzner")).toHaveAttribute("aria-disabled", "true");
    await user.click(button("Use Hetzner"));
    expect(calls("save_compute_provider")).toEqual([]);

    // A price of earlier values is not used, also where it arrives later.
    await user.selectOptions(card.getByLabelText("Location"), "Nuremberg (nbg1)");
    expect(card.getByText("cx33 · 4 processors · 8 GB · Nuremberg")).toBeVisible();
    await act(async () => quotes[0](0.02));
    expect(button("Use Hetzner")).toHaveAttribute("aria-disabled", "true");
    act(() => vi.advanceTimersByTime(QUOTE_DELAY_MS));
    await waitFor(() => expect(quotes).toHaveLength(2));
    await act(async () => quotes[1](0.01));
    expect(card.getByText("EUR 0.0100/h for each VM, at most 2 VMs")).toBeVisible();
    await user.click(button("Use Hetzner at EUR 0.0100/h"));

    await waitFor(() => expect(onAdded).toHaveBeenCalledTimes(1));
    const [saved] = calls("save_compute_provider");
    expect(saved.provider).toMatchObject({
      kind: "hetzner",
      label: "Hetzner",
      secret: "good",
      serverType: "cx33",
      location: "nbg1",
    });
    expect(saved.confirmed).toMatchObject({ terms: "t0.01" });
    expect(calls("save_executor_pool")[0].pool.executors).toEqual([
      { providerId: null },
      { providerId: "cp-ssh" },
      { providerId: "cp-hz" },
    ]);
  });

  it("CPV-FR-BWTE, RXU-FR-REFU: a price that changed is read again, and a refused pool keeps the provider", async () => {
    answers.list_compute_server_types = () => [serverType("cx33")];
    let hourly = 0.01;
    answers.quote_compute_provider = () => ({ price: { hourly, currency: "EUR" }, extraCost: true, terms: "t" });
    answers.save_compute_provider = () => {
      if (hourly === 0.02) return hetznerProvider();
      hourly = 0.02;
      throw new Error("spend_not_confirmed: The price changed. Read it again.");
    };
    let refused = true;
    answers.save_executor_pool = ({ pool }) => {
      if (refused) throw new Error("executor_pool_invalid: The pool was not saved.");
      return { ...executorPoolState(), pool };
    };
    await show("Hetzner", true);
    await user.type(screen.getByLabelText("API token"), "tok");
    act(() => vi.advanceTimersByTime(TOKEN_DELAY_MS));
    await user.click(await screen.findByRole("button", { name: "Use Hetzner at EUR 0.0100/h" }));
    expect(await screen.findByText(/The price changed/)).toBeVisible();
    act(() => vi.advanceTimersByTime(QUOTE_DELAY_MS));
    expect(await screen.findByText(/The vendor can bill more/)).toBeVisible();
    await user.click(await screen.findByRole("button", { name: "Use Hetzner at EUR 0.0200/h" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The pool was not saved.");
    refused = false;
    await user.click(button("Try again"));
    await waitFor(() => expect(onAdded).toHaveBeenCalledTimes(1));
    expect(calls("save_compute_provider")).toHaveLength(2);
  });

  const START = "https://acme.awsapps.com/start";
  const fromConfig = {
    name: "build",
    startUrl: START,
    ssoRegion: "eu-north-1",
    accountId: "111111111111",
    roleName: "Admin",
    region: "eu-west-1",
  };

  it("RXU-FR-YEKR, RXU-FR-EWSH, RXU-FR-NAPV: AWS starts with the values of the laptop, and a missing permission shows the full policy", async () => {
    answers.list_aws_sign_ins = () => [fromConfig];
    let end: { resolve: (value: unknown) => void; reject: (reason: unknown) => void };
    answers.start_compute_sign_in = () =>
      new Promise((resolve, reject) => (end = { resolve, reject }));
    answers.cancel_compute_sign_in = () => end.reject("cancelled: The sign-in was cancelled.");
    answers.list_compute_roles = () => ["Admin", "Reader"];
    answers.list_compute_server_types = ({ location }) => [
      serverType("m7i-flex.xlarge", { currency: "USD", locations: [place(location, 0.2, true)] }),
    ];
    let permitted = false;
    answers.quote_compute_provider = () => {
      if (!permitted) throw new Error("permission_missing: The role Admin does not permit ec2:RunInstances.");
      return { price: { hourly: 0.2, currency: "USD" }, extraCost: false, terms: "t" };
    };
    await show("AWS");
    expect(await screen.findByDisplayValue(START)).toBeVisible();

    // Enter goes on, because the values are there.
    expect(button("Sign in to AWS")).toHaveFocus();
    await user.click(button("Sign in to AWS"));
    expect(screen.getByText("Approve the sign-in in your browser.")).toBeVisible();
    expect(calls("start_compute_sign_in")).toEqual([{ startUrl: START, region: "eu-north-1" }]);
    await user.click(button("Cancel the sign-in"));
    await waitFor(() => expect(button("Sign in to AWS")).toHaveAttribute("aria-disabled", "false"));
    // The author did it, so it is no failure.
    expect(screen.queryByRole("alert")).toBeNull();

    await user.click(button("Sign in to AWS"));
    await act(async () =>
      end.resolve({
        signInId: "s1",
        accounts: [
          { id: "222222222222", name: "Production" },
          { id: "111111111111", name: "Build" },
        ],
      }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent("does not permit ec2:RunInstances");
    expect(screen.getByLabelText("Account")).toHaveDisplayValue("Build (111111111111)");
    const policy = JSON.parse((await screen.findByText(/"Version"/)).textContent ?? "");
    expect(policy.Statement[0].Action).toEqual(
      computeKinds().find(({ kind }) => kind === "aws")?.permissions,
    );
    permitted = true;
    await user.click(button("Check again"));
    act(() => vi.advanceTimersByTime(QUOTE_DELAY_MS));
    expect(await screen.findByRole("button", { name: "Use AWS at USD 0.20/h" })).toBeVisible();
    // The region of the profile is the one of the VMs.
    expect(calls("quote_compute_provider")[0].provider).toMatchObject({
      signInId: "s1",
      location: "eu-west-1",
      aws: { accountId: "111111111111", accountName: "Build", roleName: "Admin" },
    });
  });

  it("RXU-FR-YEKR: with no sign-in on the laptop, AWS starts with the values of the last provider", async () => {
    answers.list_compute_providers = () => [awsProvider()];
    await show("AWS");
    expect(await screen.findByDisplayValue(START)).toBeVisible();
    // The label of the other provider stays its own.
    expect(screen.queryByRole("region")).toHaveAccessibleName("Add a machine");
  });

  it("RXU-FR-VHTN, RXU-FR-PEMA, RXU-FR-TEST: a host of the configuration is saved and tested, and it asks only what the test needs", async () => {
    const good = { fingerprint: "SHA256:k", confirmed: true, system: "Linux 6.8", missing: [], price: null };
    const gpu = computeProvider({ id: "cp-gpu", label: "gpu", auth: "automatic", maskedHint: "keys" });
    answers.save_ssh_config_host = () => gpu;
    answers.save_compute_provider = ({ provider }) => ({ ...gpu, ...provider });
    const tests = [
      () => Promise.reject(new Error("ssh_auth_failed: gpu refuses the user agent.")),
      () => ({
        ...good,
        confirmed: false,
        system: null,
        keyHost: { id: "cp-edge", label: "edge" },
      }),
      () => ({ ...good, missing: ["docker"], install: { possible: false, command: "sudo apt-get" } }),
      () => ({
        ...good,
        missing: ["docker", "git"],
        install: { possible: false, needsPassword: true, command: "sudo x" },
      }),
    ];
    answers.test_compute_provider = () => tests.shift()?.();
    answers.confirm_compute_host_key = () => computeProvider({ id: "cp-edge" });
    const installs = [
      () => Promise.reject(new Error("sudo_password_refused: The host did not accept the password.")),
      () => good,
    ];
    answers.install_host_tools = () => installs.shift()?.();
    await show("A computer that you have");

    // A host that is there already cannot be chosen, so the next one is.
    expect(await screen.findByRole("radio", { name: /^Build server.*In the list already$/ })).toBeDisabled();
    await user.click(await screen.findByRole("button", { name: "Use gpu" }));
    expect(calls("save_ssh_config_host")).toEqual([{ alias: "gpu" }]);

    const name = await screen.findByLabelText("User on gpu");
    await user.clear(name);
    await user.type(name, "root{Enter}");
    expect(await screen.findByText(/first connection to edge/)).toBeVisible();
    expect(calls("save_compute_provider")[0].provider).toMatchObject({ id: "cp-gpu", user: "root" });
    await user.click(button("Confirm this host key"));
    expect(await screen.findByText("sudo apt-get")).toBeVisible();
    expect(calls("confirm_compute_host_key")).toEqual([{ id: "cp-edge", fingerprint: "SHA256:k" }]);
    await user.click(button("Check again"));
    expect(await screen.findByText(/This installs Docker and Git/)).toHaveTextContent(
      "A member of this group has the rights of an administrator of the host.",
    );
    expect(onAdded).not.toHaveBeenCalled();
    // RXU-FR-DGZL: one entry is for one try.
    const password = () => screen.getByLabelText("Your password on gpu");
    await user.type(password(), "wrong{Enter}");
    expect(await screen.findByText("The host did not accept the password.")).toBeVisible();
    expect(password()).toHaveValue("");
    await user.type(password(), "right");
    await user.click(button("Install on gpu"));
    await waitFor(() => expect(onAdded).toHaveBeenCalledTimes(1));
    expect(calls("install_host_tools")).toEqual([
      { id: "cp-gpu", password: "wrong" },
      { id: "cp-gpu", password: "right" },
    ]);
    expect(onAdded.mock.calls[0][0]).toMatchObject({ id: "cp-gpu", user: "root" });
    // It started in Global settings, so no pool changes.
    expect(calls("save_executor_pool")).toEqual([]);
  });

  it("RXU-FR-VHTN, CPV-FR-NYBS: a jump host that refused is corrected on its own record, and the first host is tested again", async () => {
    const edge = computeProvider({ id: "cp-edge", label: "edge", auth: "automatic", maxRuns: 3 });
    const gpu = computeProvider({ id: "cp-gpu", label: "gpu", auth: "automatic", jumpHostId: "cp-edge" });
    answers.list_compute_providers = () => [edge];
    answers.save_ssh_config_host = () => gpu;
    answers.save_compute_provider = ({ provider }) => ({ ...edge, ...provider });
    const host = { id: "cp-edge", label: "edge" };
    const nothing = { fingerprint: null, confirmed: false, system: null, missing: [], price: null };
    const tests = [
      { ...nothing, jumpRefused: { host, code: "ssh_auth_failed", message: "edge refuses the user." } },
      { ...nothing, fingerprint: "SHA256:k", confirmed: true, system: "Linux 6.8" },
    ];
    answers.test_compute_provider = () => tests.shift();
    await show("A computer that you have");
    // The hosts are read after the flow opened, and the focus goes to the list.
    await waitFor(() => expect(screen.getByRole("radio", { name: /^gpu/ })).toHaveFocus());
    await user.click(button("Use gpu"));
    const name = await screen.findByLabelText("User on edge");
    expect(screen.getByRole("alert")).toHaveTextContent("edge refuses the user.");
    await user.clear(name);
    await user.type(name, "root{Enter}");
    await waitFor(() => expect(onAdded).toHaveBeenCalledTimes(1));
    expect(calls("save_compute_provider")[0].provider).toMatchObject({
      id: "cp-edge",
      user: "root",
      maxRuns: 3,
    });
    expect(calls("test_compute_provider")).toEqual([{ id: "cp-gpu" }, { id: "cp-gpu" }]);
    expect(onAdded.mock.calls[0][0]).toMatchObject({ id: "cp-gpu" });
  });

  it("RXU-FR-ACQN, RXU-FR-TRGT: a vendor that the author set up before is added with one press", async () => {
    render(<AddMachine project onAdded={onAdded} onCancel={() => {}} />);
    await user.click(await screen.findByRole("button", { name: "Add Cloud" }));
    await waitFor(() => expect(onAdded).toHaveBeenCalledTimes(1));
    expect(calls("save_executor_pool")[0].pool.executors).toEqual([
      { providerId: null },
      { providerId: "cp-ssh" },
      { providerId: "cp-hz" },
    ]);
  });

  it.each<[string, Partial<ExecutorPoolState>, RegExp]>([
    ["a dev container", { devcontainer: true }, /dev container, which cannot run on another/],
    ["the login folder of Codex", { codexLoginFolder: true }, /Change it to an access token/],
  ])("RXU-FR-LDWS: a project with %s gets the reason and no question", async (_, over, reason) => {
    answers.load_executor_pool = () => executorPoolState(undefined, over);
    render(<AddMachine project onAdded={onAdded} onCancel={() => {}} />);
    expect(await screen.findByText(reason)).toBeVisible();
    expect(screen.queryByRole("button", { name: /^Choose/ })).toBeNull();
  });
});
