import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { ProjectExecution } from "./ProjectExecution";
import { resetLogBufferForTest } from "../../logging";
import {
  computeKinds,
  computeProvider,
  executionTargetState,
  hetznerProvider,
} from "../../test/computeFixtures";
import type { ExecutionTarget, ExecutionTargetState } from "../../types/compute";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

let state: ExecutionTargetState;
let refusal: string | null;
const saved = () =>
  invokeMock.mock.calls
    .filter(([name]) => name === "save_execution_target")
    .map(([, args]) => (args as { target: ExecutionTarget }).target);

afterEach(cleanup);

beforeEach(() => {
  resetLogBufferForTest();
  state = executionTargetState();
  refusal = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string, args?: { target: ExecutionTarget }) => {
    switch (command) {
      case "append_log_records":
        return Promise.resolve();
      case "load_machine_size":
        return Promise.resolve(null);
      case "list_compute_kinds":
        return Promise.resolve(computeKinds());
      case "load_execution_target":
        return Promise.resolve(state);
      case "save_execution_target":
        return refusal
          ? Promise.reject(new Error(refusal))
          : Promise.resolve({ ...state, target: args!.target });
      default:
        return Promise.reject(new Error(`unexpected command ${command}`));
    }
  });
});

const radio = (name: RegExp) => screen.findByRole("radio", { name });

describe("Project settings, Execution", () => {
  it("RXU-FR-TRGT, RXU-FR-LEAV, RXU-FR-NOIS, RXU-FR-BACP: a remote choice states what leaves and saves the target", async () => {
    const user = userEvent.setup();
    render(<ProjectExecution />);
    expect(await radio(/^Local/)).toBeChecked();
    expect(screen.queryByRole("note")).not.toBeInTheDocument();

    await user.click(await radio(/provisioned VM/));

    const note = screen.getByRole("note");
    for (const part of [/source code/, /prompts/, /credential of the agent/]) {
      expect(note).toHaveTextContent(part);
    }
    expect(screen.getByText(/Microsandbox and the local isolation settings/)).toBeVisible();
    const size = { name: "VM size of this project" };
    expect(await screen.findByRole("radiogroup", size)).toBeVisible();
    expect(await radio(/^Automatic/)).toBeChecked();
    await user.click(await radio(/^Build/));
    await waitFor(() =>
      expect(saved()).toEqual([
        { kind: "remote_vm", providerId: "cp-hz", imageDelivery: "auto" },
        { kind: "remote_vm", providerId: "cp-hz", imageDelivery: "build" },
      ]),
    );
    // A host that the author has fixes its size.
    await user.click(await radio(/over SSH/));
    await waitFor(() => expect(screen.queryByRole("radiogroup", size)).not.toBeInTheDocument());
  });

  it("CPV-FR-ONEP: a target offers the providers that provision as it needs, of each kind", async () => {
    const user = userEvent.setup();
    const vendor = computeProvider({ id: "cp-2", label: "Second vendor", provisions: true });
    state = executionTargetState({}, { providers: [computeProvider(), vendor] });
    render(<ProjectExecution />);

    await user.click(await radio(/provisioned VM/));

    await waitFor(() =>
      expect(saved()).toEqual([{ kind: "remote_vm", providerId: "cp-2", imageDelivery: "auto" }]),
    );
  });

  it("RXU-FR-REFU: a refused save shows its correction and keeps the stored choice", async () => {
    const user = userEvent.setup();
    refusal = "codex_login: Codex in login folder mode cannot run remotely.";
    render(<ProjectExecution />);

    await user.click(await radio(/over SSH/));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Codex in login folder mode cannot run remotely.",
    );
    expect(await radio(/^Local/)).toBeChecked();
  });

  it("RXU-FR-RYVS: a choice with no provider says that it is not saved and what runs use", async () => {
    const user = userEvent.setup();
    state = executionTargetState(
      { kind: "remote_vm", providerId: "cp-hz" },
      {
        providers: [
          computeProvider(),
          computeProvider({ id: "cp-ssh-2", label: "Spare server" }),
          hetznerProvider(),
        ],
      },
    );
    render(<ProjectExecution />);
    expect(await radio(/provisioned VM/)).toBeChecked();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();

    await user.click(await radio(/over SSH/));

    expect(screen.getByRole("status")).toHaveTextContent(
      "not saved, because it needs a provider. Runs of this project still use: Remote with a provisioned VM (Cloud).",
    );
    expect(saved()).toEqual([]);

    await user.selectOptions(screen.getByRole("combobox", { name: "Provider" }), "cp-ssh-2");
    await waitFor(() => expect(screen.getByRole("status")).toBeEmptyDOMElement());
    expect(saved()).toEqual([{ kind: "remote_ssh", providerId: "cp-ssh-2", imageDelivery: "auto" }]);
  });

  it("RXU-FR-DEVC: a dev container project has no choice and says why", async () => {
    state = executionTargetState({}, { devcontainer: true });
    render(<ProjectExecution />);

    expect(await screen.findByText(/dev container, which cannot run on another/)).toBeVisible();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  });
});
