import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { ExecutorLine } from "./executorLine";
import { resetLogBufferForTest } from "../../logging";
import { executorPoolState, executorView, sshExecutor } from "../../test/computeFixtures";
import { makeRun } from "../../test/graduationFixtures";
import type { GraduationRun } from "../../types";
import type { ExecutorPoolState } from "../../types/compute";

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
    if (command === "move_graduation_run") {
      return refusal ? Promise.reject(new Error(refusal)) : Promise.resolve(makeRun("r1", "queued"));
    }
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
});

describe("the executor of a run", () => {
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
});
