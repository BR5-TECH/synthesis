/**
 * What a stream row says about the pull request of its runs
 * (`../../specifications/ui/WSS-work-stream-selector.md` WSS-FR-PLYQ,
 * WSS-FR-RKNV, WSS-FR-PXYB, WSS-FR-PWJM, WSS-FR-KUHU, WSS-FR-LYHH,
 * WSS-FR-AWRS, WSS-FR-RWLB; `../../specifications/core/RPR-run-pull-request.md`
 * RPR-FR-INSP).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { WorkStreamSelector } from "./WorkStreamSelector";
import type { GraduationRun, RunPullRequest, RunPullRequestStatus, WorkStreamSummary } from "../types";
import { summary } from "../test/streamFixtures";
import { makeRun } from "../test/graduationFixtures";
import { otherCommand } from "../test/invokeMocks";
import { resetLogBufferForTest } from "../logging";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

type EventHandler = (ev: { payload: unknown }) => void;
let handlers: [string, EventHandler][] = [];
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: EventHandler) => {
    handlers.push([name, handler]);
    return Promise.resolve(() => {
      handlers = handlers.filter(([, h]) => h !== handler);
    });
  },
  emit: () => Promise.resolve(),
}));

const pr = (over: Partial<RunPullRequest> = {}): RunPullRequest => ({
  number: 42,
  url: "https://github.com/acme/app/pull/42",
  state: "open",
  head: "synthesis-work/stream/editor-work",
  base: "main",
  createdAt: "2026-09-06T10:00:00Z",
  stateCheckedAt: "2026-09-06T10:05:00Z",
  ...over,
});

let streams: WorkStreamSummary[];
let runs: GraduationRun[];
/** The answer of `get_run_pull_request`, or the refusal it gives. */
let status: RunPullRequestStatus | string;

beforeEach(() => {
  resetLogBufferForTest();
  handlers = [];
  streams = [summary({}, { aheadOfBase: 1 })];
  runs = [makeRun("r1", "completed", { streamId: "w1", targetBranch: "main" })];
  status = { targetBranch: "main", pullRequest: null, prNote: null };
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    switch (cmd) {
      case "list_work_streams":
        return streams;
      case "list_graduation_queue":
        return { projectKey: "p", runs };
      case "get_run_pull_request":
        if (typeof status === "string") throw status;
        return status;
      case "list_pull_requests":
        return [];
      default:
        return otherCommand(cmd);
    }
  });
});
afterEach(cleanup);

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);

function renderSelector() {
  const onOpenRun = vi.fn();
  render(
    <WorkStreamSelector
      inRepository
      activeBranch="main"
      onOpen={vi.fn()}
      onActivate={vi.fn(async () => ({ ok: true as const }))}
      onOpenChanges={vi.fn()}
      onOpenRun={onOpenRun}
    />,
  );
  return { onOpenRun };
}

async function openRow() {
  await userEvent.click(await screen.findByTestId("stream-selector"));
  return screen.findByTestId("stream-row-w1");
}

describe("the pull request of a row (WSS-FR-PLYQ, WSS-FR-PXYB, WSS-FR-KUHU, WSS-FR-PWJM)", () => {
  it.each([
    ["open", "main", "Pull request #42 is open"],
    ["merged", "main", "Pull request #42 is merged. The application removes the stream."],
    ["closed", "main", "Pull request #42 is closed without a merge. The stream stays."],
    ["open", "release/2.1", "Pull request #42 to release/2.1 is open"],
  ] as const)("WSS-FR-PLYQ: a pull request that is %s to %s reads in words, from get_run_pull_request of the newest completed run", async (state, targetBranch, words) => {
    status = { targetBranch, pullRequest: pr({ state }), prNote: null };
    await renderSelector();
    const row = await openRow();
    const line = await within(row).findByTestId("stream-pr-state-w1");
    expect(line.textContent).toBe(words);
    expect(line).toHaveAttribute("role", "status");
    expect(calls("get_run_pull_request")[0][1]).toEqual({ runId: "r1" });
    // The surface never refreshes and never creates (WSS-FR-PLYQ).
    expect(calls("refresh_run_pull_request")).toHaveLength(0);
    expect(calls("create_run_pull_request")).toHaveLength(0);
  });

  it("WSS-FR-PLYQ: the newest completed run of the stream is the one read, and another stream's run is not", async () => {
    runs = [
      makeRun("old", "completed", { streamId: "w1", targetBranch: "main" }),
      makeRun("other", "completed", { streamId: "w9", targetBranch: "main" }),
      makeRun("newest", "completed", { streamId: "w1", targetBranch: "main" }),
      makeRun("busy", "working", { streamId: "w1", targetBranch: "main" }),
    ];
    status = { targetBranch: "main", pullRequest: pr(), prNote: null };
    renderSelector();
    await openRow();
    await waitFor(() => expect(calls("get_run_pull_request")).toHaveLength(1));
    expect(calls("get_run_pull_request")[0][1]).toEqual({ runId: "newest" });
  });

  it("WSS-FR-RKNV: a stream with no completed run shows no pull request line", async () => {
    runs = [];
    renderSelector();
    const row = await openRow();
    await waitFor(() => expect(calls("list_graduation_queue")).toHaveLength(1));
    // Let the row take the answer of that read.
    await act(async () => {});
    expect(within(row).queryByText(/pull request/i)).toBeNull();
    expect(within(row).queryByRole("button", { name: /Open in Runs/ })).toBeNull();
    expect(calls("get_run_pull_request")).toHaveLength(0);
  });

  it.each([
    ["no_remote", "the project has no remote"],
    ["not_github", "the remote is not on GitHub"],
    ["no_token", "no GitHub token is set"],
    ["push_failed", "the push failed"],
    ["create_failed", "GitHub refused the pull request"],
    ["github_app_failed", "the GitHub App could not act"],
    ["archive_refused", "the OpenSpec archive was refused"],
  ] as const)("WSS-FR-PXYB: the note %s says in words that no pull request was made and why", async (note, reason) => {
    status = { targetBranch: "release/2.1", pullRequest: null, prNote: note };
    renderSelector();
    const row = await openRow();
    const line = await within(row).findByTestId("stream-pr-note-w1");
    expect(line.textContent).toBe(`No pull request to release/2.1: ${reason}`);
    expect(line.textContent).not.toContain(note);
    // The row keeps the action that opens the pull request by hand.
    expect(within(row).getByTestId("stream-create-pr-w1")).not.toHaveAttribute("aria-disabled");
  });

  it("WSS-FR-PWJM: a merged pull request on a stream a run holds names the reason the removal waits", async () => {
    streams = [summary({ busyRunId: "r2" }, { aheadOfBase: 1 })];
    status = { targetBranch: "main", pullRequest: pr({ state: "merged" }), prNote: null };
    renderSelector();
    const row = await openRow();
    expect(await within(row).findByTestId("stream-pr-removal-w1")).toHaveTextContent(
      "A run holds the stream, so the removal waits.",
    );
  });
});

describe("the reads of a row (WSS-FR-LYHH)", () => {
  it("WSS-FR-LYHH: a run-changed event that names the stream's run reads again, and one that names no listed run does not", async () => {
    status = { targetBranch: "main", pullRequest: pr(), prNote: null };
    renderSelector();
    const row = await openRow();
    await within(row).findByTestId("stream-pr-state-w1");
    const fire = async (runId: string, state = "working") =>
      act(async () => {
        handlers
          .filter(([name]) => name === "graduation-run-changed")
          .forEach(([, h]) => h({ payload: { runId, state } }));
      });
    status = { targetBranch: "main", pullRequest: pr({ state: "merged" }), prNote: null };
    await fire("unlisted");
    expect(calls("get_run_pull_request")).toHaveLength(1);
    await fire("r1", "completed");
    await waitFor(() => expect(calls("get_run_pull_request")).toHaveLength(2));
    expect(await within(row).findByText(/is merged/)).toBeInTheDocument();
  });

  it("WSS-FR-LYHH: a read that fails keeps the last state and says it could not be read", async () => {
    status = { targetBranch: "main", pullRequest: pr(), prNote: null };
    renderSelector();
    const row = await openRow();
    await within(row).findByTestId("stream-pr-state-w1");
    status = "unknown_run";
    await act(async () => {
      handlers
        .filter(([name]) => name === "graduation-run-changed")
        .forEach(([, h]) => h({ payload: { runId: "r1", state: "completed" } }));
    });
    expect(await within(row).findByTestId("stream-pr-unreadable-w1")).toHaveTextContent(
      "The state of the pull request could not be read.",
    );
    expect(within(row).getByTestId("stream-pr-state-w1")).toHaveTextContent("is open");
  });
});

describe("Open in Runs… (WSS-FR-AWRS, WSS-FR-RWLB)", () => {
  it("WSS-FR-AWRS: a row that shows a state offers Open in Runs…, which closes the dropdown and opens the run the row read", async () => {
    status = { targetBranch: "main", pullRequest: pr(), prNote: null };
    const { onOpenRun } = renderSelector();
    const row = await openRow();
    const open = await within(row).findByRole("button", { name: /Open the run of editor work in Runs/ });
    open.focus();
    expect(open).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(onOpenRun).toHaveBeenCalledWith("r1");
    expect(screen.queryByTestId("stream-menu")).toBeNull();
  });
});

describe("a merged pull request and the delete confirmation (WSS-FR-UFZP)", () => {
  it("WSS-FR-UFZP: for a stream whose pull request merged, Delete stream asks no Delete anyway", async () => {
    streams = [summary({}, { aheadOfBase: 3 })];
    status = { targetBranch: "main", pullRequest: pr({ state: "merged" }), prNote: null };
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_work_streams") return streams;
      if (cmd === "list_graduation_queue") return { projectKey: "p", runs };
      if (cmd === "get_run_pull_request") return status;
      if (cmd === "list_pull_requests") return [];
      if (cmd === "get_work_stream_uncommitted_paths") return [];
      return otherCommand(cmd);
    });
    renderSelector();
    const row = await openRow();
    await within(row).findByTestId("stream-pr-state-w1");
    await userEvent.click(within(row).getByTestId("stream-delete-w1"));
    expect(within(row).queryByRole("button", { name: "Delete anyway" })).toBeNull();
    expect(await within(row).findByRole("button", { name: /^Delete/ })).toBeInTheDocument();
  });
});
