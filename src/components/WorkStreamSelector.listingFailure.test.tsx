/**
 * A failed `"list work streams"` and the order of listing answers
 * (`WSS-work-stream-selector.md` WSS-FR-UTJN, WSS-FR-GHCK).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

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

import { WorkStreamSelector } from "./WorkStreamSelector";
import { flushLogs, resetLogBufferForTest } from "../logging";
import { otherCommand } from "../test/invokeMocks";
import { summary } from "../test/streamFixtures";
import type { WorkStreamSummary } from "../types";

/** One `list_work_streams` call the test answers when it chooses. */
interface HeldListing {
  resolve: (list: WorkStreamSummary[]) => void;
  reject: (e: Error) => void;
}
let listings: HeldListing[] = [];

beforeEach(() => {
  resetLogBufferForTest();
  handlers = [];
  listings = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "list_work_streams")
      return new Promise((resolve, reject) => listings.push({ resolve, reject }));
    return otherCommand(cmd);
  });
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

function renderSelector() {
  return render(
    <WorkStreamSelector
      inRepository
      activeBranch="main"
      onOpen={vi.fn()}
      onActivate={vi.fn(async () => ({ ok: true as const }))}
      onRequestMergeCommit={vi.fn(async () => null)}
      onOpenChanges={vi.fn()}
      onOpenRun={vi.fn()}
    />,
  );
}

const openMenu = async () => {
  await userEvent.click(await screen.findByTestId("stream-selector"));
  return screen.findByTestId("stream-menu");
};

/** WSS-FR-JBYF: what the backend sends after any change to the streams. */
function streamsChanged() {
  act(() => {
    for (const [name, handler] of handlers) if (name === "work-streams-changed") handler({ payload: null });
  });
}

function logRecords(message: string): Array<{ level: string }> {
  flushLogs();
  return invokeMock.mock.calls
    .filter((c) => c[0] === "append_log_records")
    .flatMap((c) => (c[1] as { records: Array<Record<string, unknown>> }).records)
    .filter((r) => r.message === message) as never;
}

describe("a failed listing (WSS-FR-UTJN)", () => {
  it("WSS-FR-UTJN: the dropdown says the streams could not be read, in place of the empty text, and logs", async () => {
    renderSelector();
    await waitFor(() => expect(listings).toHaveLength(1));
    await act(async () => listings[0].reject(new Error("git_unavailable")));

    const menu = await openMenu();
    expect(within(menu).getByRole("alert")).toHaveTextContent("Work streams could not be read.");
    expect(within(menu).queryByText("This project holds no work stream yet.")).not.toBeInTheDocument();
    expect(logRecords("work streams could not be listed")).toHaveLength(1);
  });

  it("WSS-FR-UTJN, WSS-FR-DGAG: the resting label says the streams are unavailable, not 0 streams", async () => {
    renderSelector();
    await waitFor(() => expect(listings).toHaveLength(1));
    await act(async () => listings[0].reject(new Error("git_unavailable")));

    const control = await screen.findByTestId("stream-selector");
    await waitFor(() => expect(control).toHaveTextContent("Streams unavailable"));
    expect(control).not.toHaveTextContent("0 streams");
    expect(control).toHaveAccessibleName("Work streams: Streams unavailable");
  });

  it("WSS-FR-UTJN, LOG-FR-20: the failure log carries the refusal code and not the text of the refusal", async () => {
    renderSelector();
    await waitFor(() => expect(listings).toHaveLength(1));
    await act(async () => listings[0].reject(new Error("io_failed: /Users/someone/private/repo")));
    await screen.findByText("Streams unavailable");

    const records = logRecords("work streams could not be listed") as unknown as Array<{
      fields?: Record<string, unknown>;
    }>;
    expect(records).toHaveLength(1);
    expect(records[0].fields).toEqual({ code: "io_failed" });
    expect(JSON.stringify(records[0])).not.toContain("/Users/someone");
  });

  it("WSS-FR-UTJN: the next listing that answers restores the count in the label", async () => {
    renderSelector();
    await waitFor(() => expect(listings).toHaveLength(1));
    await act(async () => listings[0].reject(new Error("git_unavailable")));
    await screen.findByText("Streams unavailable");

    const asked = listings.length;
    streamsChanged();
    await waitFor(() => expect(listings.length).toBeGreaterThan(asked));
    await act(async () => {
      for (const held of listings.slice(asked)) held.resolve([summary()]);
    });

    expect(await screen.findByText("1 stream")).toBeInTheDocument();
    expect(screen.queryByText("Streams unavailable")).not.toBeInTheDocument();
  });

  it("WSS-FR-UTJN: the next listing that answers replaces the line", async () => {
    renderSelector();
    await waitFor(() => expect(listings).toHaveLength(1));
    await act(async () => listings[0].reject(new Error("git_unavailable")));
    const menu = await openMenu();
    expect(within(menu).getByText("Work streams could not be read.")).toBeInTheDocument();

    const asked = listings.length;
    streamsChanged();
    await waitFor(() => expect(listings.length).toBeGreaterThan(asked));
    // Every listing still out answers: only the newest decides what shows.
    await act(async () => {
      for (const held of listings.slice(asked)) held.resolve([]);
    });

    expect(await within(menu).findByText("This project holds no work stream yet.")).toBeInTheDocument();
    expect(within(menu).queryByText("Work streams could not be read.")).not.toBeInTheDocument();
  });
});

describe("the newest listing answer renders alone (WSS-FR-GHCK)", () => {
  it("WSS-FR-GHCK: an older failure that lands late does not replace a newer answer", async () => {
    renderSelector();
    await waitFor(() => expect(listings).toHaveLength(1));
    streamsChanged();
    await waitFor(() => expect(listings).toHaveLength(2));

    await act(async () => listings[1].resolve([summary()]));
    expect(await screen.findByText("1 stream")).toBeInTheDocument();
    await act(async () => listings[0].reject(new Error("late failure")));

    expect(screen.getByText("1 stream")).toBeInTheDocument();
    const menu = await openMenu();
    expect(within(menu).queryByText("Work streams could not be read.")).not.toBeInTheDocument();
  });

  it("WSS-FR-GHCK: an older success that lands late does not replace a newer failure", async () => {
    renderSelector();
    await waitFor(() => expect(listings).toHaveLength(1));
    streamsChanged();
    await waitFor(() => expect(listings).toHaveLength(2));

    await act(async () => listings[1].reject(new Error("git_unavailable")));
    await act(async () => listings[0].resolve([summary()]));

    const menu = await openMenu();
    expect(within(menu).getByText("Work streams could not be read.")).toBeInTheDocument();
  });

  it("WSS-FR-GHCK: an answer that arrives after the unmount changes nothing", async () => {
    const view = renderSelector();
    await waitFor(() => expect(listings).toHaveLength(1));
    const consoleError = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      view.unmount();
      await act(async () => listings[0].resolve([summary()]));
      expect(consoleError).not.toHaveBeenCalled();
      expect(screen.queryByTestId("stream-selector")).not.toBeInTheDocument();
    } finally {
      consoleError.mockRestore();
    }
  });

  it("WSS-FR-GHCK, WSS-FR-JVUF: an answer of a listing made in a repository changes nothing once the project is out of a repository", async () => {
    const view = renderSelector();
    await waitFor(() => expect(listings).toHaveLength(1));
    view.rerender(
      <WorkStreamSelector
        inRepository={false}
        activeBranch="main"
        onOpen={vi.fn()}
        onActivate={vi.fn(async () => ({ ok: true as const }))}
        onRequestMergeCommit={vi.fn(async () => null)}
        onOpenChanges={vi.fn()}
        onOpenRun={vi.fn()}
      />,
    );

    await act(async () => listings[0].resolve([summary()]));

    // WSS-FR-JVUF: outside a Git repository there is no selector at all.
    expect(screen.queryByTestId("stream-selector")).not.toBeInTheDocument();
    expect(screen.queryByText("1 stream")).not.toBeInTheDocument();
  });
});
