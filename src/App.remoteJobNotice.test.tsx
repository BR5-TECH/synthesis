/**
 * The notification of a job of a remote agent at the App seam
 * (`NTF-notifications.md` NTF-FR-LBYK).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, waitFor } from "@testing-library/react";

import App from "./App";
import { resetLogBufferForTest } from "./logging";
import { resetAppPreferencesCache } from "./state/appPreferences";
import { resetLayoutPreferencesCache } from "./state/layoutPreferences";
import { mintAddress } from "./state/notificationAddress";
import { resetNotifications } from "./state/notifications";
import { resetPanelReveals } from "./state/panelReveal";
import { resetToasts } from "./state/toasts";
import {
  activeWorktreePath,
  defaultInvoke,
  enterIde,
  resetAppFixture,
} from "./test/appFixtures";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
const { eventHandlers } = vi.hoisted(() => ({
  eventHandlers: {} as Record<string, Array<(e: { payload?: unknown }) => void>>,
}));
vi.mock("@tauri-apps/api/event", () => ({
  emit: vi.fn(),
  listen: vi.fn(async (name: string, handler: (e: { payload?: unknown }) => void) => {
    (eventHandlers[name] ??= []).push(handler);
    return () => {
      eventHandlers[name] = (eventHandlers[name] ?? []).filter((h) => h !== handler);
    };
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => null }));
vi.mock("@tauri-apps/api/window", () => {
  const win = {
    setResizable: async () => {},
    setMaximizable: async () => {},
    setSize: async () => {},
    isMaximized: async () => false,
    unmaximize: async () => {},
    maximize: async () => {},
    outerSize: async () => ({ width: 1440, height: 900 }),
    onResized: async () => () => {},
    scaleFactor: async () => 1,
  };
  return {
    LogicalSize: class {
      constructor(
        public width: number,
        public height: number,
      ) {}
    },
    getCurrentWindow: () => win,
    availableMonitors: async () => [],
  };
});

function fireBusEvent(name: string, payload?: unknown) {
  for (const h of [...(eventHandlers[name] ?? [])]) h({ payload });
}

beforeEach(() => {
  resetAppFixture();
  resetAppPreferencesCache();
  resetLayoutPreferencesCache();
  resetPanelReveals();
  resetNotifications();
  resetToasts();
  resetLogBufferForTest();
  for (const k in eventHandlers) delete eventHandlers[k];
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) =>
    defaultInvoke(cmd, args),
  );
  vi.stubGlobal("matchMedia", vi.fn().mockReturnValue({ matches: true }));
  vi.spyOn(document, "hasFocus").mockReturnValue(false);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("the raise of a job of a remote agent", () => {
  it("NTF-FR-LBYK: an ended job calls the author to its discussion", async () => {
    render(<App />);
    await enterIde();
    await waitFor(() => expect(eventHandlers["remote-job-attention"]).toHaveLength(1));
    act(() =>
      fireBusEvent("remote-job-attention", {
        kind: "settled",
        state: "done",
        agentName: "Scribe",
        discussionId: "d1",
        delegationId: "rd-1",
        taskId: "rd-1-1",
      }),
    );
    const posts = () => invokeMock.mock.calls.filter((c) => c[0] === "post_notification");
    await waitFor(() => expect(posts()).toHaveLength(1));
    expect((posts()[0][1] as { request: Record<string, unknown> }).request).toMatchObject({
      key: "remote-job:rd-1:rd-1-1",
      title: "The job of Scribe has ended",
      payload: mintAddress("~/dev/acme", activeWorktreePath, {
        kind: "discussion",
        discussionId: "d1",
      }),
    });
  });
});
