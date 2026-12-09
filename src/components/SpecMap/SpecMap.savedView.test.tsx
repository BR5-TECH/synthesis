/**
 * SMP-FR-JVCU / SMI-FR-QWOP: the Map tab starts from the saved view of the
 * project. The saved state of the inspector applies while it docks; the
 * overlay keeps its default.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { SpecMap } from ".";
import type { LayoutPreferences } from "../../types";
import {
  patchLayoutPreferences,
  resetLayoutPreferencesCache,
} from "../../state/layoutPreferences";
import { makeStore, setWindowWidth } from "../../test/specMapRender";

vi.mock("../../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
}));

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

let stored: LayoutPreferences | null;

beforeEach(() => {
  stored = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "load_layout_preferences") return stored;
    if (cmd === "save_layout_preferences") {
      stored = args?.preferences as LayoutPreferences;
      return undefined;
    }
    if (cmd === "append_log_records") return undefined;
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
  resetLayoutPreferencesCache();
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  resetLayoutPreferencesCache();
});

const inspector = () => screen.queryByRole("complementary", { name: "Inspector" });

async function renderSavedMap(windowWidth: number) {
  setWindowWidth(windowWidth);
  const { store } = makeStore();
  render(<SpecMap store={store} onOpenArtifact={vi.fn()} projectKey="/p" />);
  await waitFor(() => expect(store.snapshot().status).toBe("ready"));
  return store;
}

describe("the saved inspector (SMP-FR-JVCU, SMI-FR-QWOP)", () => {
  it("SMP-FR-JVCU, SMI-FR-QWOP: a docked inspector saved closed starts closed", async () => {
    stored = { mapView: { inspectorOpen: false } };
    await renderSavedMap(1440);
    await waitFor(() => expect(inspector()).toBeNull());
    expect(screen.getByRole("button", { name: "inspector" })).toBeInTheDocument();
  });

  it("SMP-FR-JVCU, SMI-FR-QWOP: below 1160px the overlay starts closed, even where the docked inspector was saved open", async () => {
    stored = { mapView: { inspectorOpen: true } };
    const store = await renderSavedMap(1159);
    await waitFor(() => expect(store.snapshot().savedInspectorOpen).toBe(true));
    expect(inspector()).toBeNull();
  });

  it("SMP-FR-JVCU, SMI-FR-QWOP: closing the docked inspector saves it closed for the next session", async () => {
    stored = {};
    await renderSavedMap(1440);
    fireEvent.click(within(inspector()!).getByRole("button", { name: "Hide inspector" }));
    const record = await patchLayoutPreferences("/p", {});
    expect(record.mapView?.inspectorOpen).toBe(false);

    // A new session of the same project starts with the inspector closed.
    cleanup();
    resetLayoutPreferencesCache();
    await renderSavedMap(1440);
    await waitFor(() => expect(inspector()).toBeNull());
  });

  it("SMP-FR-JVCU, SMI-FR-QWOP: opening the docked inspector saves it open; opening and closing the overlay saves nothing", async () => {
    stored = { mapView: { inspectorOpen: false } };
    await renderSavedMap(1440);
    await waitFor(() => expect(inspector()).toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "inspector" }));
    expect((await patchLayoutPreferences("/p", {})).mapView?.inspectorOpen).toBe(true);

    cleanup();
    resetLayoutPreferencesCache();
    stored = {};
    await renderSavedMap(1159);
    fireEvent.click(screen.getByRole("button", { name: "inspector" }));
    fireEvent.click(within(inspector()!).getByRole("button", { name: "Hide inspector" }));
    expect((await patchLayoutPreferences("/p", {})).mapView?.inspectorOpen).toBeUndefined();
  });
});
