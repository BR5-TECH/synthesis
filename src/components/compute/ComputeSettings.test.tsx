import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { ComputeSettings } from "./ComputeSettings";
import { resetLogBufferForTest } from "../../logging";
import { computeMachine, computeProvider, hetznerProvider } from "../../test/computeFixtures";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

/** What each command answers. A command with no answer is rejected. */
let answers: Record<string, (args: Record<string, unknown>) => unknown>;
const calls = (command: string) =>
  invokeMock.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

afterEach(cleanup);

beforeEach(() => {
  resetLogBufferForTest();
  answers = {
    append_log_records: () => undefined,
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
    expect(machine).toHaveTextContent("Cloud · acme · Feature");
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

  it("RXU-FR-TEST, RXU-FR-SPND: confirms the host key of an SSH host and the spend of a Hetzner provider", async () => {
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
        };
      }
      return confirmed
        ? { fingerprint: "SHA256:abc", confirmed: true, system: "Linux 6.8", missing: ["docker"], price: null }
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
    expect(await ssh.findByText(/Missing: docker/)).toBeVisible();
    expect(calls("confirm_compute_host_key")).toEqual([
      { id: "cp-ssh", fingerprint: "SHA256:abc" },
    ]);

    const hetzner = within(await card("Cloud"));
    await user.click(hetzner.getByRole("button", { name: "Test connection" }));
    const price = await hetzner.findByText(/One VM costs EUR 0\.0120\/h/);
    expect(price).toHaveTextContent("has the architecture amd64");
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
      { kind: "hetzner", id: "cp-hz", secret: null },
    ]);
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(hetzner.getByRole("button", { name: "Edit" })).toHaveFocus());
    await waitFor(() =>
      expect(hetzner.queryByRole("button", { name: "Confirm the spend" })).not.toBeInTheDocument(),
    );
    await user.click(hetzner.getByRole("button", { name: "Test connection" }));
    await user.click(await hetzner.findByRole("button", { name: "Confirm the spend" }));
    await waitFor(() =>
      expect(calls("confirm_compute_spend")).toEqual([
        { id: "cp-hz", price: { hourly: 0.012, currency: "EUR" } },
      ]),
    );
  });

  it("RXU-FR-FORM, RXU-FR-SECR: an edit with an empty secret keeps the stored one, and a refusal shows", async () => {
    const user = userEvent.setup();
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
    expect(provider).toMatchObject({ secret: undefined, passphrase: undefined });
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
    expect(row.getByRole("alert")).toHaveTextContent("the vendor rejects the API token");

    await user.click(screen.getByRole("button", { name: "Check now" }));
    expect(await row.findByText(/Does not answer/)).toBeVisible();

    await user.click(row.getByRole("button", { name: "Remove the record of vm-1" }));
    expect(row.getByText(/can still exist and cost money/)).toBeVisible();
    expect(calls("forget_compute_machine")).toEqual([]);
    await user.click(row.getByRole("button", { name: "Confirm removal of the record of vm-1" }));
    await waitFor(() => expect(calls("forget_compute_machine")).toEqual([{ id: "vm-1" }]));
  });

  it("RXU-FR-FORM, RXU-FR-MKQW, RXU-FR-PKDG: a new Hetzner provider lists the server types of its token and saves the end choice", async () => {
    const user = userEvent.setup();
    const type = (name: string, architecture: string, offered: boolean) => ({
      name,
      architecture,
      cores: 4,
      memoryGb: 8,
      currency: "EUR",
      locations: [{ name: "fsn1", hourly: 0.012, offered }],
    });
    answers.list_compute_server_types = () => [
      type("cx33", "amd64", true),
      type("cx43", "amd64", false),
      type("cax21", "arm64", true),
    ];
    answers.save_compute_provider = () => hetznerProvider();
    render(<ComputeSettings />);

    await user.click(await screen.findByRole("button", { name: "Add Hetzner" }));
    const form = within(screen.getByRole("form", { name: "Add Hetzner provider" }));
    // With no token there is no list, so the type is text.
    expect(form.getByRole("textbox", { name: "Server type" })).toHaveValue("cx33");
    await user.type(form.getByLabelText("Label"), "Cloud");
    await user.type(form.getByLabelText("API token"), "tok");
    await user.click(form.getByRole("button", { name: "List the server types" }));
    const types = await form.findByRole("combobox", { name: "Server type" });
    expect(calls("list_compute_server_types")).toEqual([
      { kind: "hetzner", id: null, secret: "tok" },
    ]);
    expect(
      within(types).getByRole("option", { name: "cx33: amd64, 4 CPU, 8 GB, EUR 0.0120/h" }),
    ).toBeEnabled();
    expect(within(types).getByRole("option", { name: /cx43.*not available/ })).toBeDisabled();

    await user.selectOptions(types, "cax21");
    const when = form.getByRole("combobox", { name: "Destroy the VM" });
    expect(when).toHaveDisplayValue("When the pull request is merged");
    expect(when).toHaveAccessibleDescription(/apply with each choice/);
    await user.selectOptions(when, "When the work of the run is done");
    await user.click(form.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(calls("save_compute_provider")).toHaveLength(1));
    const [{ provider }] = calls("save_compute_provider") as [{ provider: object }];
    expect(provider).toMatchObject({ serverType: "cax21", destroyWhen: "work_done" });
  });
});
