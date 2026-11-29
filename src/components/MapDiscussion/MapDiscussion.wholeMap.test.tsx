/**
 * The way back from a node to the whole-map discussion
 * (`SMP-specification-map.md` SMP-FR-XASD, SMP-FR-HZIG, SMP-FR-YLRJ): the
 * **Whole map** control of the header, and Cancel and Escape in the opening
 * composer of a node. The backend is mocked at `invoke`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));
vi.mock("../../events", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../events")>()),
  onDiscussionChanged: async () => () => {},
}));
// No log flush timer may outlive its test.
vi.mock("../../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
  flushLogs: vi.fn(),
}));

import { logDebug } from "../../logging";
import { clearConversationThreads } from "../../state/conversationThreads";
import { clearAllDiscussionSessions } from "../../state/discussionSession";
import { resetDiscussionFocus } from "../../state/discussionFocus";
import { resetAgentRegistry } from "../../state/agentRegistry";
import { resetProjectIdentity } from "../../state/projectIdentity";
import { resetToasts } from "../../state/toasts";
import { SpecMapSessionStore } from "../../state/specMap/session";
import { callsOf, mapBackend } from "../../test/mapColumnBackend";
import { ITEM_NODE, SPEC_NODE, mapThread } from "../../test/mapPlanFixtures";
import type { Discussion } from "../../types";
import { resetMapPlanFallbackForTest } from "../MapPlanProposal";
import { MapDiscussionColumn } from "./Column";

let store: SpecMapSessionStore;

const backend = (threads: Discussion[] = []) => mapBackend(invokeMock, threads);

async function renderColumn() {
  render(<MapDiscussionColumn store={store} selected={null} planTool />);
  await screen.findByTestId("map-discussion-column");
}

const wholeMap = () => screen.queryByTestId("map-discussion-whole-map");
const field = (name: string) => screen.findByRole("textbox", { name });
const focused = (name: string) =>
  waitFor(() => expect(screen.getByRole("textbox", { name })).toHaveFocus());
/** SMP-FR-IHFM: the look-up of a Discuss has answered, with a thread or none. */
const lookedUp = (found: boolean) =>
  waitFor(() =>
    expect(logDebug).toHaveBeenCalledWith(["frontend"], "map discussion of a node looked up", { found }),
  );

/** Discuss on a node that has no open thread, and wait for its focused composer. */
async function discussNewNode() {
  act(() => store.discuss(ITEM_NODE));
  await lookedUp(false);
  await focused("Discuss this node");
}

beforeEach(() => {
  resetMapPlanFallbackForTest();
  invokeMock.mockReset();
  vi.mocked(logDebug).mockClear();
  clearConversationThreads();
  store = new SpecMapSessionStore();
  resetAgentRegistry();
  clearAllDiscussionSessions();
  resetDiscussionFocus();
  resetProjectIdentity();
  resetToasts();
});

afterEach(cleanup);

describe("the Whole map control (SMP-FR-XASD)", () => {
  it("SMP-FR-XASD: a node thread shows the control beside the node name", async () => {
    backend([mapThread("n1", ["about the node"], SPEC_NODE)]);
    await renderColumn();
    await screen.findByTestId("comment-thread-n1");
    const control = wholeMap();
    expect(control).toHaveAccessibleName("Back to the whole-map discussion");
    expect(control).toHaveTextContent("Whole map");
    expect(screen.getByTestId("map-discussion-node")).toHaveTextContent("Specification map");
  });

  it("SMP-FR-XASD: the opening composer of a node shows the control", async () => {
    backend([mapThread("m1", ["map"])]);
    await renderColumn();
    await screen.findByTestId("comment-thread-m1");
    await discussNewNode();
    expect(wholeMap()).toBeInTheDocument();
  });

  it("SMP-FR-XASD: a whole-map thread and the whole-map composer show no control", async () => {
    backend([mapThread("m1", ["map"])]);
    await renderColumn();
    await screen.findByTestId("comment-thread-m1");
    expect(wholeMap()).toBeNull();
    const user = userEvent.setup();
    await user.click(screen.getByTestId("discussion-new"));
    expect(await field("Discuss the map")).toBeInTheDocument();
    expect(wholeMap()).toBeNull();
  });

  it("SMP-FR-XASD: the control shows the open whole-map thread with the latest updated_at", async () => {
    const b = backend([
      mapThread("m1", ["older"], null, { updatedAt: "2026-01-01T00:00:00Z" }),
      mapThread("n1", ["node"], ITEM_NODE, { updatedAt: "2026-01-09T00:00:00Z" }),
      mapThread("m2", ["newer"], null, { updatedAt: "2026-01-03T00:00:00Z" }),
      mapThread("m3", ["settled"], null, { updatedAt: "2026-01-08T00:00:00Z", resolved: true }),
    ]);
    store.selectDiscussionThread("n1");
    await renderColumn();
    await screen.findByTestId("comment-thread-n1");
    const user = userEvent.setup();
    await user.click(wholeMap() as HTMLElement);
    expect(await screen.findByTestId("comment-thread-m2")).toHaveTextContent("newer");
    expect(store.snapshot().discussion).toMatchObject({ threadId: "m2", composing: false, node: null });
    expect(wholeMap()).toBeNull();
    await focused("Reply to thread m2");
    expect(logDebug).toHaveBeenCalledWith(["frontend"], "map discussion returns to the whole map", {
      thread: true,
    });
    expect(callsOf(b, "open_map_discussion")).toHaveLength(0);
  });

  it("SMP-FR-XASD: with no open whole-map thread, the control shows the focused whole-map composer", async () => {
    const b = backend([mapThread("n1", ["node"], ITEM_NODE)]);
    await renderColumn();
    await screen.findByTestId("comment-thread-n1");
    const user = userEvent.setup();
    await user.click(wholeMap() as HTMLElement);
    await focused("Discuss the map");
    expect(screen.getByTestId("discussion-new")).toHaveAttribute("data-active", "true");
    expect(wholeMap()).toBeNull();
    expect(callsOf(b, "open_map_discussion")).toHaveLength(0);
  });

  it("SMP-FR-XASD: on a map with no thread at all, the control of a node composer shows the whole-map composer", async () => {
    backend([]);
    await renderColumn();
    await discussNewNode();
    // The map has no thread, so the column has no tab row to leave the node with.
    expect(screen.queryByRole("tablist")).toBeNull();
    const user = userEvent.setup();
    await user.click(wholeMap() as HTMLElement);
    await focused("Discuss the map");
    expect(screen.queryByRole("textbox", { name: "Discuss this node" })).toBeNull();
    expect(wholeMap()).toBeNull();
  });
});

describe("Cancel in the opening composer of a node (SMP-FR-HZIG)", () => {
  it("SMP-FR-HZIG: the composer of a node shows Cancel with no text in it", async () => {
    backend([]);
    await renderColumn();
    await discussNewNode();
    expect(screen.getByRole("textbox", { name: "Discuss this node" })).toHaveValue("");
    expect(screen.getByRole("button", { name: "Cancel" })).toBeInTheDocument();
  });

  it("SMP-FR-HZIG: the empty composer of a whole-map thread keeps the shared rule and shows no Cancel", async () => {
    backend([]);
    await renderColumn();
    expect(await field("Discuss the map")).toHaveValue("");
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
  });

  it("SMP-FR-HZIG: Cancel shows the thread shown before the Discuss, not the latest whole-map thread", async () => {
    backend([
      mapThread("m1", ["older"], null, { updatedAt: "2026-01-01T00:00:00Z" }),
      mapThread("m2", ["newer"], null, { updatedAt: "2026-01-03T00:00:00Z" }),
    ]);
    store.selectDiscussionThread("m1");
    await renderColumn();
    await screen.findByTestId("comment-thread-m1");
    await discussNewNode();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(await screen.findByTestId("comment-thread-m1")).toHaveTextContent("older");
    expect(store.snapshot().discussion).toMatchObject({ threadId: "m1", composing: false, node: null });
    await focused("Reply to thread m1");
  });

  it("SMP-FR-HZIG: Cancel shows a node thread that the column showed before the Discuss", async () => {
    backend([mapThread("m1", ["map"]), mapThread("n1", ["the spec"], SPEC_NODE)]);
    store.selectDiscussionThread("n1");
    await renderColumn();
    await screen.findByTestId("comment-thread-n1");
    await discussNewNode();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(await screen.findByTestId("comment-thread-n1")).toBeInTheDocument();
  });

  it("SMP-FR-HZIG: where the column showed no thread before the Discuss, Cancel acts as Whole map", async () => {
    backend([
      mapThread("m1", ["older"], null, { updatedAt: "2026-01-01T00:00:00Z" }),
      mapThread("m2", ["newer"], null, { updatedAt: "2026-01-03T00:00:00Z" }),
    ]);
    await renderColumn();
    await screen.findByTestId("comment-thread-m1");
    const user = userEvent.setup();
    await user.click(screen.getByTestId("discussion-new"));
    await field("Discuss the map");
    await discussNewNode();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    // Whole map shows the latest whole-map thread, not the first tab.
    expect(await screen.findByTestId("comment-thread-m2")).toHaveTextContent("newer");
    expect(logDebug).toHaveBeenCalledWith(["frontend"], "map discussion node composer cancelled", {
      returned: "whole map",
    });
  });

  it("SMP-FR-HZIG: on a map with no thread, Cancel shows the whole-map composer", async () => {
    backend([]);
    await renderColumn();
    await discussNewNode();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await focused("Discuss the map");
    expect(screen.queryByRole("textbox", { name: "Discuss this node" })).toBeNull();
  });

  it("SMP-FR-HZIG: Cancel discards the text of the composer", async () => {
    const b = backend([mapThread("m1", ["map"])]);
    await renderColumn();
    await screen.findByTestId("comment-thread-m1");
    await discussNewNode();
    const user = userEvent.setup();
    await user.type(screen.getByRole("textbox", { name: "Discuss this node" }), "a thought");
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await screen.findByTestId("comment-thread-m1");
    act(() => store.discuss(ITEM_NODE));
    expect(await field("Discuss this node")).toHaveValue("");
    expect(callsOf(b, "open_map_discussion")).toHaveLength(0);
  });
});

describe("Escape in the opening composer of a node (SMP-FR-YLRJ)", () => {
  it("SMP-FR-YLRJ: Escape in the composer of a node with no text acts as Cancel", async () => {
    backend([mapThread("m1", ["map"]), mapThread("m2", ["other"])]);
    store.selectDiscussionThread("m2");
    await renderColumn();
    await screen.findByTestId("comment-thread-m2");
    await discussNewNode();
    const user = userEvent.setup();
    await user.keyboard("{Escape}");
    expect(await screen.findByTestId("comment-thread-m2")).toBeInTheDocument();
    expect(store.snapshot().discussion.composing).toBe(false);
  });

  it("SMP-FR-YLRJ: Escape in the composer of a node with text in it does not cancel", async () => {
    backend([mapThread("m1", ["map"])]);
    await renderColumn();
    await screen.findByTestId("comment-thread-m1");
    await discussNewNode();
    const user = userEvent.setup();
    await user.type(screen.getByRole("textbox", { name: "Discuss this node" }), "keep this");
    await user.keyboard("{Escape}");
    expect(screen.getByRole("textbox", { name: "Discuss this node" })).toHaveValue("keep this");
    expect(store.snapshot().discussion).toMatchObject({ composing: true, node: ITEM_NODE });
    expect(screen.queryByTestId("comment-thread-m1")).toBeNull();
  });

  it("SMP-FR-YLRJ: Escape in the empty composer of a whole-map thread does nothing", async () => {
    backend([mapThread("m1", ["map"])]);
    await renderColumn();
    await screen.findByTestId("comment-thread-m1");
    const user = userEvent.setup();
    await user.click(screen.getByTestId("discussion-new"));
    await user.click(await field("Discuss the map"));
    await user.keyboard("{Escape}");
    expect(screen.getByRole("textbox", { name: "Discuss the map" })).toBeInTheDocument();
    expect(store.snapshot().discussion).toMatchObject({ composing: true, node: null });
  });
});
