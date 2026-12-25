import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { ExecutorLine } from "./executorLine";
import { resetLogBufferForTest } from "../../logging";
import { awsProvider, computeKinds, executorPoolState, executorView, sshExecutor } from "../../test/computeFixtures";
import { makeRun } from "../../test/graduationFixtures";
import type { GraduationRun } from "../../types";
import type { ExecutorPoolState, ExecutorView } from "../../types/compute";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

let state: ExecutorPoolState;
let refusal: string | null;

const onHost = { id: "cp-ssh", label: "Build server", kind: "ssh_host" } as const;
const here = { id: null, label: "This machine", kind: "this_machine" } as const;
const stopped = (reason: string): Partial<GraduationRun> => ({
  executor: onHost,
  interruption: { reason, at: "2026-12-24T10:00:00Z", detail: "" } as GraduationRun["interruption"],
});

const onAws = (over: Partial<ExecutorView> = {}) =>
  executorView({ providerId: "cp-aws", label: "Amazon", kind: "vm_provider", ...over });

afterEach(cleanup);

beforeEach(() => {
  resetLogBufferForTest();
  refusal = null;
  state = executorPoolState([
    sshExecutor({ state: "no_answer", message: "No SSH connection." }),
    executorView(),
    sshExecutor({ providerId: "cp-2", label: "Full server", state: "full" }),
  ]);
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string) => {
    if (command === "append_log_records") return Promise.resolve();
    if (command === "load_executor_pool") return Promise.resolve(state);
    const price = { hourly: 0.2, currency: "USD" };
    if (command === "list_compute_providers") {
      return Promise.resolve([awsProvider({ confirmedPrice: price })]);
    }
    if (command === "list_compute_kinds") return Promise.resolve(computeKinds());
    if (command === "test_compute_provider") return Promise.resolve({ missing: [], price });
    if (command === "start_compute_sign_in") {
      return Promise.resolve({ signInId: "s1", accounts: [] });
    }
    if (command === "save_compute_provider") {
      state = executorPoolState([onAws()]);
      return Promise.resolve(awsProvider());
    }
    if (command === "open_settings_window") return Promise.resolve();
    if (command === "move_graduation_run") {
      return refusal ? Promise.reject(new Error(refusal)) : Promise.resolve(makeRun("r1", "queued"));
    }
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
});

describe("the executor of a run", () => {
  it("RXU-FR-NAPV, RXU-FR-XJOD: a missing permission shows the policy at once, and only Check again tests", async () => {
    const user = userEvent.setup();
    const aws = { id: "cp-aws", label: "Amazon", kind: "vm_provider" } as const;
    state = executorPoolState([onAws({ state: "refused", message: "x", code: "permission_missing" })]);
    const run = makeRun("r1", "interrupted", { ...stopped("remote_failed"), executor: aws });
    const onMoved = vi.fn();
    render(<ExecutorLine run={run} onMoved={onMoved} />);
    await user.click(await screen.findByRole("button", { name: "Show the permissions: Amazon" }));
    expect(await screen.findByText(/"ec2:RunInstances"/)).toBeVisible();
    const tests = () => invokeMock.mock.calls.filter(([name]) => name === "test_compute_provider");
    expect(tests()).toEqual([]);
    expect(onMoved).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(onMoved).toHaveBeenCalledTimes(1));
    expect(tests()).toHaveLength(1);
  });

  it("GRU-FR-EXNM: is named where the project has more than this machine", async () => {
    const shown = render(
      <ExecutorLine run={makeRun("r1", "working", { executor: here })} onMoved={() => {}} />,
    );
    expect(await screen.findByRole("region", { name: "Executor" })).toHaveTextContent(
      "Executor: This machine",
    );
    expect(screen.queryByRole("button")).not.toBeInTheDocument();

    // A run on a provider names it also where the pool holds this machine alone.
    state = executorPoolState([executorView()]);
    shown.unmount();
    render(
      <>
        <ExecutorLine run={makeRun("r2", "working", { executor: here })} onMoved={() => {}} />
        <ExecutorLine run={makeRun("r3", "working", { executor: onHost })} onMoved={() => {}} />
      </>,
    );
    await act(async () => {});
    expect(screen.getAllByRole("region").map((region) => region.textContent)).toEqual([
      "Executor: Build server",
    ]);
  });

  it("GRU-FR-WAIX: only a run that its executor stopped says that it continues by itself", async () => {
    const shown = render(
      <ExecutorLine
        run={makeRun("r1", "interrupted", stopped("remote_failed"))}
        onMoved={() => {}}
      />,
    );
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Build server does not answer. The run continues by itself when it answers.",
    );
    shown.unmount();

    render(
      <>
        <ExecutorLine run={makeRun("r1", "interrupted", stopped("author_pause"))} onMoved={() => {}} />
        <ExecutorLine run={makeRun("r2", "working", { executor: onHost })} onMoved={() => {}} />
      </>,
    );
    // A run that works offers no move.
    expect(await screen.findAllByRole("button", { name: "Move to another executor" })).toHaveLength(1);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("GRU-FR-MVEX: a move says what can be lost, offers the ready executors, and shows a refusal", async () => {
    const user = userEvent.setup();
    const onMoved = vi.fn();
    refusal = "executor_full: This executor has no room for one more run.";
    render(
      <ExecutorLine run={makeRun("r1", "interrupted", stopped("remote_failed"))} onMoved={onMoved} />,
    );

    await user.click(await screen.findByRole("button", { name: "Move to another executor" }));
    expect(screen.getByText(/they are lost/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Move to Full server" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Move to This machine" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("no room for one more run");
    expect(onMoved).not.toHaveBeenCalled();

    refusal = null;
    await user.click(screen.getByRole("button", { name: "Move to This machine" }));
    await waitFor(() => expect(onMoved).toHaveBeenCalledTimes(1));
    expect(invokeMock).toHaveBeenCalledWith("move_graduation_run", { runId: "r1", executor: null });
  });

  it("RXU-FR-XJOD, RXU-FR-FYIR: a run that stopped at its executor offers the act that corrects it", async () => {
    const user = userEvent.setup();
    const aws = { id: "cp-aws", label: "Amazon", kind: "vm_provider" } as const;
    state = executorPoolState([onAws({ state: "refused", message: "x", code: "login_required" })]);
    const run = makeRun("r1", "interrupted", { ...stopped("remote_failed"), executor: aws });
    const shown = render(<ExecutorLine run={run} onMoved={() => {}} />);
    await user.click(await screen.findByRole("button", { name: "Sign in again: Amazon" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("save_compute_provider", {
        provider: expect.objectContaining({ id: "cp-aws", signInId: "s1" }),
        confirmed: null,
      }),
    );

    expect(
      await screen.findByText("Amazon is corrected. The runs that stopped there continue by themselves."),
    ).toBeVisible();

    shown.unmount();
    state = executorPoolState([onAws({ state: "refused", message: "x", code: "image_missing" })]);
    render(<ExecutorLine run={run} onMoved={() => {}} />);
    await user.click(await screen.findByRole("button", { name: "Edit: Amazon" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("open_settings_window", {
        section: "global/compute:cp-aws",
      }),
    );
  });
});
