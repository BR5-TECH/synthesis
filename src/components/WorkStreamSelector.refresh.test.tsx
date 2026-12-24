/**
 * The Refresh button of the work streams dropdown
 * (`../../specifications/ui/WSS-work-stream-selector.md` WSS-FR-ZTQB,
 * WSS-FR-HNYC).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { WorkStreamSelector } from "./WorkStreamSelector";
import { resetLogBufferForTest } from "../logging";
import { resetOpenPullRequestsForTest } from "../state/openPullRequests";
import { otherCommand } from "../test/invokeMocks";
import { summary } from "../test/streamFixtures";
import type { WorkStreamSummary } from "../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => undefined),
  emit: () => Promise.resolve(),
}));

let streams: WorkStreamSummary[];
/** Settles the refresh that runs. */
let finish: { resolve: (answer: unknown) => void; reject: (reason: unknown) => void };

beforeEach(() => {
  resetLogBufferForTest();
  resetOpenPullRequestsForTest();
  streams = [summary()];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    switch (cmd) {
      case "list_work_streams":
        return Promise.resolve(streams);
      case "list_graduation_queue":
        return Promise.resolve({ projectKey: "p", runs: [] });
      case "list_pull_requests":
        return Promise.resolve([]);
      case "refresh_stream_pull_requests":
        return new Promise((resolve, reject) => (finish = { resolve, reject }));
      default:
        return otherCommand(cmd);
    }
  });
});
afterEach(cleanup);

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).length;
const toggle = () => userEvent.click(screen.getByTestId("stream-selector"));
const button = () => screen.getByRole("menuitem", { name: "Refresh streams from GitHub" });

async function openMenu() {
  render(
    <WorkStreamSelector
      inRepository
      activeBranch="main"
      onActivate={vi.fn(async () => ({ ok: true as const }))}
      onOpenRun={vi.fn()}
    />,
  );
  await toggle();
  await screen.findByTestId("stream-row-w1");
}

describe("the Refresh button (WSS-FR-ZTQB, WSS-FR-HNYC)", () => {
  it("WSS-FR-ZTQB, WSS-FR-HNYC: one refresh runs at a time, and a merged stream then leaves the open dropdown", async () => {
    await openMenu();
    act(() => button().focus());
    expect(screen.getByRole("tooltip")).toHaveTextContent("Refresh streams from GitHub");
    await userEvent.click(button());
    expect(button()).toHaveAttribute("aria-busy", "true");
    // A disabled button would lose the focus in a browser; jsdom does not show it.
    expect(button()).toBeEnabled();
    expect(button()).toHaveAttribute("aria-disabled", "true");
    expect(button()).toHaveFocus();

    // Still busy, and still one refresh, after a close and an open.
    await toggle();
    await toggle();
    expect(button()).toHaveAttribute("aria-busy", "true");
    await userEvent.click(button());
    expect(calls("refresh_stream_pull_requests")).toBe(1);

    // Each open reads the list too, so count from here.
    const pullsBefore = calls("list_pull_requests");
    streams = [];
    await act(async () => finish.resolve({ unread: 0 }));

    await waitFor(() => expect(screen.queryByTestId("stream-row-w1")).toBeNull());
    expect(screen.getByTestId("stream-menu")).toBeInTheDocument();
    expect(button()).toHaveAttribute("aria-busy", "false");
    expect(screen.queryByTestId("stream-refresh-problem")).toBeNull();
    await waitFor(() => expect(calls("list_pull_requests")).toBeGreaterThan(pullsBefore));
  });

  it.each([
    ["one unread state", () => finish.resolve({ unread: 1 }), "The state of 1 pull request could not be read from GitHub."],
    ["more unread states", () => finish.resolve({ unread: 2 }), "The state of 2 pull requests could not be read from GitHub."],
    ["a refused refresh", () => finish.reject("no_project_open"), "The streams could not be refreshed from GitHub."],
  ])("WSS-FR-HNYC: %s is said in words until the next refresh or the close", async (_name, settle, words) => {
    await openMenu();
    await userEvent.click(button());
    await act(async () => settle());
    expect(await screen.findByRole("alert")).toHaveTextContent(words);

    await userEvent.click(button());
    expect(screen.queryByRole("alert")).toBeNull();
    await act(async () => settle());
    await screen.findByRole("alert");

    await toggle();
    await toggle();
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
