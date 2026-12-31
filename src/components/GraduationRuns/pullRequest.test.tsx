/**
 * The pull request of a stream run in the graduation section
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-KWNI,
 * GRU-FR-IMYZ, GRU-FR-UUPT, GRU-FR-DLMZ, GRU-FR-MJKP, GRU-FR-UFPW,
 * GRU-FR-RSNM, GRU-FR-QHZO, GRU-FR-DSAJ, GRU-FR-MLPX, GRU-FR-NRUK;
 * `../../../specifications/ui/GRH-graduation-history.md` GRH-FR-NWBA;
 * `../../../specifications/core/RPR-run-pull-request.md` RPR-FR-AWLL).
 */

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { resetLogBufferForTest } from "../../logging";
import { resetAppPreferencesCache } from "../../state/appPreferences";
import { forgetEveryDraft } from "../../state/escalationDrafts";
import { forgetEverything } from "../../state/graduationSelection";
import { makeMergeRun, makePrSummaryRun, makeQueue, makeRun } from "../../test/graduationFixtures";
import { pickSelector } from "../../test/selectors";
import type {
  GraduationQueue,
  GraduationRun,
  RunPullRequest,
  RunPullRequestStatus,
} from "../../types";
import { GraduationRuns } from ".";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

const invoked = vi.mocked(invoke);
const listened = vi.mocked(listen);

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

let queue: GraduationQueue;
/** What `get_run_pull_request` answers, or the refusal it gives. */
let status: RunPullRequestStatus | string;
let refreshed: RunPullRequestStatus;
let created: RunPullRequestStatus | string;

beforeEach(() => {
  status = { targetBranch: "main", pullRequest: null, prNote: null };
  refreshed = { targetBranch: "main", pullRequest: pr({ state: "merged" }), prNote: null };
  created = { targetBranch: "main", pullRequest: pr(), prNote: null };
  invoked.mockReset();
  invoked.mockImplementation(async (command: string) => {
    switch (command) {
      case "list_graduation_queue":
        return queue;
      case "load_app_preferences":
        return { graduationRailWidthFraction: 0.2 };
      case "list_work_streams":
        return [];
      case "get_run_pull_request":
        if (typeof status === "string") throw status;
        return status;
      case "refresh_run_pull_request":
        return refreshed;
      case "create_run_pull_request":
        if (typeof created === "string") throw created;
        return created;
      case "append_log_records":
        return undefined;
      default:
        return undefined;
    }
  });
  listened.mockReset();
  listened.mockImplementation(async () => () => {});
  resetAppPreferencesCache();
  forgetEverything();
  forgetEveryDraft();
  resetLogBufferForTest();
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const calls = (command: string) => invoked.mock.calls.filter(([name]) => name === command);
const region = () => screen.getByLabelText("The selected run");

/** Serve one run, open the section on the **All** view, and wait for the region. */
async function serve(run: GraduationRun) {
  queue = makeQueue([run]);
  render(<GraduationRuns />);
  await screen.findByTestId("graduation-section");
  await waitFor(() => expect(calls("list_graduation_queue").length).toBeGreaterThan(0));
  await pickSelector("Run view", "all");
  await screen.findByTestId("graduation-provenance");
}

/** Fire `"graduation run changed"` for a run. */
async function fireRunChanged(runId: string, state = "completed") {
  const handlers = listened.mock.calls
    .filter(([name]) => name === "graduation-run-changed")
    .map(([, handler]) => handler as (event: { payload: unknown }) => void);
  expect(handlers.length).toBeGreaterThan(0);
  await act(async () => {
    for (const handler of handlers) handler({ payload: { runId, state } });
  });
}

describe("the target branch (GRU-FR-KWNI, GRU-FR-IMYZ, GRU-FR-UUPT)", () => {
  it("RPR-FR-SRXY, GRU-FR-KWNI, GRU-FR-IMYZ: a stream run in every state states its target branch, read for the selected run", async () => {
    status = { targetBranch: "release/2.1", pullRequest: null, prNote: null };
    await serve(makeRun("r1", "working", { targetBranch: "release/2.1" }));

    const line = await screen.findByTestId("graduation-target-branch");
    expect(line).toHaveTextContent("Pull request target: release/2.1");
    expect(line).toHaveAttribute("role", "status");
    expect(calls("get_run_pull_request")[0][1]).toEqual({ runId: "r1" });
    // A run that is not completed says nothing about a pull request yet.
    expect(screen.queryByTestId("graduation-pull-request")).toBeNull();
    expect(screen.queryByTestId("graduation-push-only")).toBeNull();
  });

  it("GRU-FR-IMYZ: the section reads again on a run-changed event that names the run, and not for another run", async () => {
    await serve(makeRun("r1", "completed", { targetBranch: "main" }));
    await waitFor(() => expect(calls("get_run_pull_request")).toHaveLength(1));

    status = { targetBranch: "main", pullRequest: pr({ state: "closed" }), prNote: null };
    await fireRunChanged("other-run");
    expect(calls("get_run_pull_request")).toHaveLength(1);
    await fireRunChanged("r1");
    await waitFor(() => expect(calls("get_run_pull_request")).toHaveLength(2));
    expect(await screen.findByTestId("graduation-pull-request")).toHaveTextContent(
      "Pull request #42 is closed without a merge",
    );
  });

  it("GRU-FR-UUPT, RPR-FR-SOHA: a pull run, a PR summary run and a run with no stream render no target branch and no pull request line, and read nothing", async () => {
    for (const run of [
      makeMergeRun("m1", "completed", { targetBranch: "main" }),
      makePrSummaryRun("p1", "completed"),
      makeRun("d1", "completed", { streamId: "", streamName: "", targetBranch: "main" }),
    ]) {
      cleanup();
      invoked.mockClear();
      await serve(run);
      expect(screen.queryByTestId("graduation-target-branch")).toBeNull();
      expect(screen.queryByTestId("graduation-pull-request-lines")).toBeNull();
      expect(calls("get_run_pull_request")).toHaveLength(0);
    }
  });
});

describe("the pull request line (GRU-FR-DLMZ, GRU-FR-MJKP, GRU-FR-UFPW)", () => {
  it.each([
    ["open", "Pull request #42 is open", null],
    ["merged", "Pull request #42 is merged", "The application removes the stream."],
    ["closed", "Pull request #42 is closed without a merge", "The stream stays."],
  ] as const)(
    "RPR-FR-AWLL, GRU-FR-DLMZ, GRU-FR-MJKP: a %s pull request reads in words, with its address as escaped text",
    async (state, words, after) => {
      status = {
        targetBranch: "main",
        pullRequest: pr({ state, url: "https://github.com/acme/app/pull/42?x=<b>1</b>" }),
        prNote: null,
      };
      await serve(makeRun("r1", "completed", { targetBranch: "main" }));
      const line = await screen.findByTestId("graduation-pull-request");
      expect(line).toHaveTextContent(words);
      expect(line).toHaveAttribute("role", "status");
      // The address is text: no element is made from it.
      expect(within(line).getByTestId("graduation-pull-request-url").textContent).toContain("<b>1</b>");
      expect(line.querySelector("b")).toBeNull();
      if (after) expect(within(line).getByTestId("graduation-pull-request-after")).toHaveTextContent(after);
      else expect(within(line).queryByTestId("graduation-pull-request-after")).toBeNull();
      // The line states when the state was last read.
      expect(within(line).getByTestId("graduation-pull-request-read")).toHaveTextContent("State read");
      expect(line.querySelector("time")).toHaveAttribute("datetime", "2026-09-06T10:05:00Z");
    },
  );

  it("GRU-FR-DLMZ: the same line stands on every run that ended in the pull request", async () => {
    const pull = pr();
    status = { targetBranch: "main", pullRequest: pull, prNote: null };
    queue = makeQueue([
      makeRun("r1", "completed", { targetBranch: "main", pullRequest: pull }),
      makeRun("r2", "completed", { targetBranch: "main", pullRequest: pull }),
    ]);
    render(<GraduationRuns />);
    await screen.findByTestId("graduation-section");
    await pickSelector("Run view", "all");
    const rows = await screen.findAllByTestId("graduation-row");
    for (const row of rows) {
      await userEvent.click(row);
      expect(await screen.findByTestId("graduation-pull-request")).toHaveTextContent(
        "Pull request #42 is open",
      );
    }
  });

  it("GRU-FR-UFPW: a completed run with neither a pull request nor a note says none exists yet and offers no Create pull request", async () => {
    await serve(makeRun("r1", "completed", { targetBranch: "main" }));
    expect(await screen.findByTestId("graduation-pull-request-none")).toHaveTextContent(
      "No pull request exists yet.",
    );
    expect(within(region()).queryByRole("button", { name: "Create pull request" })).toBeNull();
    expect(within(region()).queryByRole("button", { name: "Refresh pull request" })).toBeNull();
  });
});

describe("the push-only line and Create pull request (GRU-FR-RSNM, GRU-FR-QHZO)", () => {
  it.each([
    ["no_remote", "the project has no remote"],
    ["not_github", "the remote is not on GitHub"],
    ["no_token", "no GitHub token is set"],
    ["push_failed", "the push failed"],
    ["create_failed", "GitHub refused the pull request"],
    ["github_app_failed", "the GitHub App could not act"],
    ["archive_refused", "the OpenSpec archive was refused"],
  ] as const)("RPR-FR-WWSJ, GRU-FR-RSNM: the note %s reads in words and offers Create pull request", async (note, reason) => {
    status = { targetBranch: "main", pullRequest: null, prNote: note };
    await serve(makeRun("r1", "completed", { targetBranch: "main" }));
    const line = await screen.findByTestId("graduation-push-only");
    expect(line).toHaveTextContent(`No pull request was made: ${reason}.`);
    expect(line.textContent).not.toContain(note);
    expect(within(region()).getByRole("button", { name: "Create pull request" })).toBeEnabled();
  });

  it("GRU-FR-QHZO, GRU-FR-ZMHB: Create pull request invokes the operation, disables the run's controls while it runs, and a success replaces the push-only line", async () => {
    status = { targetBranch: "main", pullRequest: null, prNote: "no_token" };
    await serve(makeRun("r1", "completed", { targetBranch: "main", prNote: "no_token" }));
    await screen.findByTestId("graduation-push-only");
    let release: (value: RunPullRequestStatus) => void = () => {};
    invoked.mockImplementation(async (command: string) => {
      if (command === "create_run_pull_request") {
        return new Promise<RunPullRequestStatus>((resolve) => {
          release = resolve;
        });
      }
      if (command === "list_graduation_queue") return queue;
      if (command === "load_app_preferences") return { graduationRailWidthFraction: 0.2 };
      return undefined;
    });
    await userEvent.click(within(region()).getByRole("button", { name: "Create pull request" }));
    await waitFor(() => expect(calls("create_run_pull_request")).toHaveLength(1));
    expect(calls("create_run_pull_request")[0][1]).toEqual({ runId: "r1" });
    expect(within(region()).getByRole("button", { name: "Create pull request" })).toBeDisabled();
    await act(async () => release(created as RunPullRequestStatus));
    expect(await screen.findByTestId("graduation-pull-request")).toHaveTextContent(
      "Pull request #42 is open",
    );
    expect(screen.queryByTestId("graduation-push-only")).toBeNull();
  });

  it.each([
    ["a refusal of the call", "pull_request_not_applicable" as const, null],
    [
      "an end that made no pull request",
      { targetBranch: "main", pullRequest: null, prNote: "github_app_failed" } as RunPullRequestStatus,
      "No pull request was made: the GitHub App could not act.",
    ],
  ])("GRU-FR-QHZO, GRU-FR-KQPE: %s renders beside the action row and keeps the push-only line", async (_name, answer, words) => {
    status = { targetBranch: "main", pullRequest: null, prNote: "no_remote" };
    created = answer;
    await serve(makeRun("r1", "completed", { targetBranch: "main", prNote: "no_remote" }));
    await screen.findByTestId("graduation-push-only");
    await userEvent.click(within(region()).getByRole("button", { name: "Create pull request" }));
    const refusal = await screen.findByTestId("graduation-action-refusal");
    expect(refusal).toHaveAttribute("role", "alert");
    expect(refusal.textContent).not.toMatch(/pull_request_not_applicable|github_app_failed/);
    if (words) expect(refusal).toHaveTextContent(words);
    expect(screen.queryByText("Created the pull request.")).toBeNull();
    expect(screen.getByTestId("graduation-push-only")).toBeInTheDocument();
  });

  it("GRU-FR-MJKP: a closed pull request offers Create pull request", async () => {
    status = { targetBranch: "main", pullRequest: pr({ state: "closed" }), prNote: null };
    await serve(makeRun("r1", "completed", { targetBranch: "main" }));
    await screen.findByTestId("graduation-pull-request");
    expect(within(region()).getByRole("button", { name: "Create pull request" })).toBeEnabled();
  });
});

describe("Refresh pull request (GRU-FR-DSAJ, GRU-FR-MLPX, GRU-FR-NRUK)", () => {
  it("GRU-FR-DSAJ: a run that holds a pull request offers Refresh pull request, which renders the new state", async () => {
    status = { targetBranch: "main", pullRequest: pr(), prNote: null };
    await serve(makeRun("r1", "completed", { targetBranch: "main" }));
    await screen.findByTestId("graduation-pull-request");
    // An open pull request offers no Create pull request.
    expect(within(region()).queryByRole("button", { name: "Create pull request" })).toBeNull();
    await userEvent.click(within(region()).getByRole("button", { name: "Refresh pull request" }));
    await waitFor(() => expect(calls("refresh_run_pull_request")).toHaveLength(1));
    expect(calls("refresh_run_pull_request")[0][1]).toEqual({ runId: "r1" });
    expect(await screen.findByTestId("graduation-pull-request")).toHaveTextContent(
      "Pull request #42 is merged",
    );
    expect(screen.getByTestId("graduation-pull-request-after")).toHaveTextContent(
      "The application removes the stream.",
    );
  });

  it("GRU-FR-MLPX: a read that fails leaves the line as it was and says the state could not be read", async () => {
    status = { targetBranch: "main", pullRequest: pr(), prNote: null };
    await serve(
      makeRun("r1", "completed", { targetBranch: "main", pullRequest: pr(), prNote: null }),
    );
    await screen.findByTestId("graduation-pull-request");
    // The next read fails: the line stands as the last read left it.
    status = "unknown_run";
    await fireRunChanged("r1");
    expect(await screen.findByTestId("graduation-pull-request-unreadable")).toHaveTextContent(
      "The state of the pull request could not be read.",
    );
    expect(screen.getByTestId("graduation-pull-request")).toHaveTextContent("Pull request #42 is open");
  });

  it("GRU-FR-NRUK: the lines are status regions and both actions are reachable by keyboard", async () => {
    status = { targetBranch: "main", pullRequest: pr({ state: "closed" }), prNote: null };
    await serve(makeRun("r1", "completed", { targetBranch: "main" }));
    await screen.findByTestId("graduation-pull-request");
    expect(screen.getByTestId("graduation-target-branch")).toHaveAttribute("role", "status");
    expect(screen.getByTestId("graduation-pull-request")).toHaveAttribute("role", "status");
    const refresh = within(region()).getByRole("button", { name: "Refresh pull request" });
    refresh.focus();
    expect(refresh).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(calls("refresh_run_pull_request")).toHaveLength(1));
  });
});

describe("the rail row (GRH-FR-NWBA)", () => {
  it("GRH-FR-NWBA: a row of a stream run names the target branch, and a completed one says its pull request state, from the listing and with no read", async () => {
    queue = makeQueue([
      makeRun("r1", "completed", {
        targetBranch: "main",
        pullRequest: pr({ state: "merged" }),
      }),
      makeRun("r2", "completed", { targetBranch: "release/2.1", prNote: "no_token" }),
      makeRun("r3", "working", { targetBranch: "main" }),
    ]);
    render(<GraduationRuns />);
    await screen.findByTestId("graduation-section");
    await pickSelector("Run view", "all");
    const rows = await screen.findAllByTestId("graduation-row");
    const text = rows.map((row) => row.textContent ?? "");
    expect(text[0]).toContain("To main");
    expect(text[0]).toContain("Pull request #42 merged");
    expect(text[1]).toContain("To release/2.1");
    expect(text[1]).toContain("No pull request made");
    expect(text[2]).toContain("To main");
    expect(text[2]).not.toContain("Pull request");
    // The rail costs no read of its own.
    expect(calls("get_run_pull_request").length).toBeLessThanOrEqual(1);
  });

  it("GRU-FR-UUPT: a pull run's row names no target branch", async () => {
    queue = makeQueue([makeMergeRun("m1", "completed", { targetBranch: "main" })]);
    render(<GraduationRuns />);
    await screen.findByTestId("graduation-section");
    await pickSelector("Run view", "all");
    await screen.findAllByTestId("graduation-row");
    expect(screen.queryByTestId("graduation-row-target")).toBeNull();
  });
});
