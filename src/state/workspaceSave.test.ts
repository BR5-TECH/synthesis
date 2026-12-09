import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { WorkspaceState } from "../types";
import { resetLogBufferForTest } from "../logging";
import {
  WORKSPACE_SAVE_DELAY_MS,
  bindWorkspaceSource,
  flushWorkspaceSave,
  releaseWorkspaceSave,
  resetWorkspaceSaveForTest,
  scheduleWorkspaceSave,
} from "./workspaceSave";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

let saved: WorkspaceState[];
let failSave: boolean;

const strip = (active: string): WorkspaceState => ({ version: 1, activeTab: active, tabs: [] });

beforeEach(() => {
  vi.useFakeTimers();
  saved = [];
  failSave = false;
  resetWorkspaceSaveForTest();
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "save_workspace_state") {
      if (failSave) return Promise.reject(new Error("disk full"));
      saved.push(args?.state as WorkspaceState);
      return Promise.resolve();
    }
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});

afterEach(() => {
  vi.runOnlyPendingTimers();
  vi.useRealTimers();
  resetWorkspaceSaveForTest();
  resetLogBufferForTest();
});

describe("workspace save", () => {
  it("TAB-FR-WQPN: a burst of changes saves once, after the delay, with the strip as it stands then", async () => {
    let active = "a";
    bindWorkspaceSource("/p", () => strip(active));
    scheduleWorkspaceSave();
    active = "b";
    scheduleWorkspaceSave();
    await vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS - 1);
    expect(saved).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(saved).toEqual([strip("b")]);
  });

  it("TAB-FR-WQPN: a flush writes at once, and an equal record is not written twice", async () => {
    bindWorkspaceSource("/p", () => strip("a"));
    scheduleWorkspaceSave();
    await flushWorkspaceSave();
    expect(saved).toEqual([strip("a")]);
    await flushWorkspaceSave();
    await vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS);
    expect(saved).toHaveLength(1);
  });

  it("TAB-FR-WQPN: nothing is saved before a source is bound, or after it is unbound", async () => {
    scheduleWorkspaceSave();
    await flushWorkspaceSave();
    bindWorkspaceSource("/p", () => strip("a"));
    bindWorkspaceSource(null, null);
    scheduleWorkspaceSave();
    await vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS);
    await flushWorkspaceSave();
    expect(saved).toEqual([]);
  });

  it("TAB-FR-WQPN: a change of project drops the save not yet written", async () => {
    bindWorkspaceSource("/a", () => strip("from-a"));
    scheduleWorkspaceSave();
    bindWorkspaceSource("/b", () => strip("from-b"));
    await vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS);
    expect(saved).toEqual([]);
    await flushWorkspaceSave();
    expect(saved).toEqual([strip("from-b")]);
  });

  it("TAB-FR-WQPN: a failed save never rejects the flush, and the next change saves again", async () => {
    bindWorkspaceSource("/p", () => strip("a"));
    failSave = true;
    await expect(flushWorkspaceSave()).resolves.toBeUndefined();
    expect(saved).toEqual([]);
    failSave = false;
    scheduleWorkspaceSave();
    await vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS);
    expect(saved).toEqual([strip("a")]);
  });

  it("TAB-FR-WQPN: a source that throws never rejects the flush", async () => {
    bindWorkspaceSource("/p", () => {
      throw new Error("bad tab");
    });
    await expect(flushWorkspaceSave()).resolves.toBeUndefined();
    expect(saved).toEqual([]);
  });

  it("TAB-FR-WQPN: after a held flush no save is written, until the project changes or the hold is released", async () => {
    let active = "a";
    bindWorkspaceSource("/p", () => strip(active));
    await flushWorkspaceSave({ hold: true });
    expect(saved).toEqual([strip("a")]);
    active = "b";
    scheduleWorkspaceSave();
    await vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS * 4);
    expect(saved).toEqual([strip("a")]);
    releaseWorkspaceSave();
    await vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS);
    expect(saved).toEqual([strip("a"), strip("b")]);

    await flushWorkspaceSave({ hold: true });
    bindWorkspaceSource("/q", () => strip("q"));
    scheduleWorkspaceSave();
    await vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS);
    expect(saved[saved.length - 1]).toEqual(strip("q"));
  });

  it("TAB-FR-WQPN: a timer started before a held flush does not fire after it", async () => {
    let active = "a";
    bindWorkspaceSource("/p", () => strip(active));
    scheduleWorkspaceSave();
    active = "b";
    await flushWorkspaceSave({ hold: true });
    active = "c";
    await vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS * 2);
    expect(saved).toEqual([strip("b")]);
  });
});
