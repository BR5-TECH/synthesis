import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../../logging";
import { awsProvider, computeKinds, serverType } from "../../test/computeFixtures";
import type { ProjectSize } from "../../types/compute";
import { ProjectMachineSize } from "./ProjectMachineSize";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const provider = awsProvider();
const quote = {
  price: { hourly: 1.5, currency: "USD" },
  architecture: "amd64",
  extraCost: true,
  terms: "digest",
};
const own: ProjectSize = {
  size: { serverType: "t3.large", disk: { gb: 80 } },
  ...quote,
  confirmed: true,
};
let stored: ProjectSize | null;
let refusal: string | null;
const saves = () =>
  invokeMock.mock.calls.filter(([name]) => name === "save_machine_size").map(([, args]) => args);

afterEach(cleanup);

beforeEach(() => {
  resetLogBufferForTest();
  stored = null;
  refusal = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string, args: Record<string, unknown>) => {
    switch (command) {
      case "append_log_records":
        return Promise.resolve();
      case "list_compute_kinds":
        return Promise.resolve(computeKinds());
      case "load_machine_size":
        return Promise.resolve(stored);
      case "list_compute_server_types":
        return Promise.resolve(
          ["m7i-flex.xlarge", "t3.large"].map((name) =>
            serverType(name, { locations: [{ name: "us-east-1", hourly: 0.2, offered: true }] }),
          ),
        );
      case "quote_machine_size":
        return Promise.resolve(quote);
      case "save_machine_size":
        if (refusal) return Promise.reject(new Error(refusal));
        stored = args.size ? { ...own, size: args.size as ProjectSize["size"] } : null;
        return Promise.resolve(stored);
      default:
        return Promise.reject(new Error(`unexpected command ${command}`));
    }
  });
});

const radio = (name: RegExp) => screen.findByRole("radio", { name });

describe("Project settings, VM size", () => {
  it("RXU-FR-BACP, RXU-FR-TXHM: a project uses another size after its price is confirmed, and can go back", async () => {
    const user = userEvent.setup();
    render(<ProjectMachineSize provider={provider} />);
    const usual = await radio(/^Use the size of the provider/);
    expect(usual).toBeChecked();
    expect(screen.getByText("m7i-flex.xlarge, 80 GB disk")).toBeVisible();

    await user.click(await radio(/another size/));
    await user.click(await radio(/^t3.large/));
    expect(
      screen.getByText(
        "This size is not used yet. New VMs of this project have: m7i-flex.xlarge, 80 GB disk.",
      ),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Check the price" }));
    const price = await screen.findByText(/One VM costs USD 1\.50\/h/);
    // A held Enter key does not confirm the price.
    expect(price).toHaveFocus();
    expect(price).toHaveTextContent("The vendor can bill more");
    expect(price).toHaveTextContent("At most 2 VMs exist at one time.");

    // The price is not that of a larger disk.
    await user.type(screen.getByRole("spinbutton", { name: /Disk IOPS/ }), "4000");
    expect(screen.queryByText(/One VM costs/)).not.toBeInTheDocument();
    expect(saves()).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Check the price" }));
    await user.click(await screen.findByRole("button", { name: "Confirm and use this size" }));

    expect(await screen.findByText(/New VMs of this project have this size/)).toBeVisible();
    expect(await radio(/another size/)).toHaveFocus();
    const size = { serverType: "t3.large", disk: { gb: 80, iops: 4000 } };
    expect(saves()).toEqual([{ providerId: "cp-aws", size, quote }]);

    await user.click(usual);
    await waitFor(() => expect(saves()[1]).toEqual({ providerId: "cp-aws", size: null, quote: null }));
    expect(usual).toBeChecked();
  });

  it.each([
    ["an old confirmation", { ...own, confirmed: false }, /The provider changed after you confirmed/],
    [
      "a damaged size",
      { ...own, size: null, price: null, confirmed: false },
      /stored VM size of this project cannot be read/,
    ],
  ])("RXU-FR-ZLNN: %s says that no new VM starts", async (_, size, sentence) => {
    stored = size;
    render(<ProjectMachineSize provider={provider} />);

    expect(await screen.findByRole("alert")).toHaveTextContent(sentence);
    expect(screen.getByRole("alert")).toHaveTextContent("no new VM starts");
    expect(await radio(/another size/)).toBeChecked();
    expect(screen.getByRole("button", { name: "Check the price" })).toBeVisible();
  });

  it("RXU-FR-TXHM: a refused return to the size of the provider keeps the size of the project", async () => {
    const user = userEvent.setup();
    stored = own;
    refusal = "compute_store_failed: The settings could not be saved.";
    render(<ProjectMachineSize provider={provider} />);

    await user.click(await radio(/^Use the size of the provider/));

    expect(await screen.findByRole("alert")).toHaveTextContent("The settings could not be saved.");
    expect(await radio(/another size/)).toBeChecked();
    expect(screen.getByRole("textbox", { name: "Server type" })).toHaveValue("t3.large");
  });
});
