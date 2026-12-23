import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";

import { resetAppPreferencesCache } from "../../state/appPreferences";
import { forgetEveryDraft } from "../../state/escalationDrafts";
import { forgetEverything } from "../../state/graduationSelection";
import { makeLogPage, makeQueue, makeRun } from "../../test/graduationFixtures";
import type { GraduationRun } from "../../types";
import { GraduationRuns } from ".";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

const invoked = vi.mocked(invoke);
let run: GraduationRun;

const waiting = makeRun("r1", "waiting", {
  targetBranch: "main",
  pullRequest: {
    number: 7,
    url: "https://github.com/acme/platform/pull/7",
    head: "synthesis-work/stream/editor-work",
    base: "main",
    state: "open",
    stateCheckedAt: "2026-09-06T09:00:00Z",
    createdAt: "2026-09-06T09:00:00Z",
  },
  assist: {
    attemptsUsed: 2,
    attemptLimit: 3,
    mode: "off",
    waitReason: "check_failed",
    lastAction: { kind: "pushed", at: "2026-09-06T09:05:00Z" },
    stopped: false,
  },
});

beforeEach(() => {
  run = waiting;
  invoked.mockReset();
  invoked.mockImplementation(async (command: string) => {
    switch (command) {
      case "list_graduation_queue":
        return makeQueue([run]);
      case "load_app_preferences":
        return { graduationRailWidthFraction: 0.2 };
      case "list_work_streams":
        return [];
      case "get_graduation_capacity":
        return { limit: 1, inUse: 0, waitingForSlot: [] };
      case "read_graduation_logs":
        return makeLogPage({ status: "empty", entries: [] });
      case "get_run_pull_request":
        return { targetBranch: "main", pullRequest: run.pullRequest, prNote: null };
      case "append_log_records":
      case "stop_run_assistance":
        return undefined;
      default:
        throw new Error(`unexpected command: ${command}`);
    }
  });
  resetAppPreferencesCache();
  forgetEverything();
  forgetEveryDraft();
});
afterEach(cleanup);

describe("the assistance of a waiting run", () => {
  it("GRU-FR-PWAT, GRU-FR-FUXL, GRU-FR-KTBD: the region says why the run waits, the attempts and that no agent acts, and stops assistance", async () => {
    render(<GraduationRuns />);
    const region = await screen.findByRole("region", { name: "The selected run" });

    const line = await within(region).findByTestId("graduation-assistance");
    expect(line).toHaveTextContent("Assisted work: a check failed · 2 of 3 attempts used");
    expect(line).toHaveTextContent("Last action: the agent pushed a commit");
    expect(line).toHaveTextContent("Assistance is off for this project");

    await userEvent.click(within(region).getByRole("button", { name: "Stop assistance" }));
    await waitFor(() =>
      expect(invoked).toHaveBeenCalledWith("stop_run_assistance", { runId: "r1" }),
    );
    expect(within(region).queryByRole("button", { name: "Discard run" })).toBeNull();
  });
});
