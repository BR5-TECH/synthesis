// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";

import { choosePageView, pageViewChosen, resetPageViewsForTest, restorePageViews } from "./pageView";
import { patchLayoutPreferences, resetLayoutPreferencesCache } from "./layoutPreferences";
import * as logging from "../logging";
import type { LayoutPreferences } from "../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

let stored: LayoutPreferences;
let failSave: boolean;

beforeEach(() => {
  stored = {};
  failSave = false;
  vi.restoreAllMocks();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "load_layout_preferences") return Promise.resolve({ ...stored });
    if (cmd === "save_layout_preferences") {
      if (failSave) return Promise.reject(new Error("disk full"));
      stored = args?.preferences as LayoutPreferences;
      return Promise.resolve();
    }
    if (cmd === "append_log_records") return Promise.resolve();
    return Promise.reject(new Error(`unexpected invoke ${cmd}`));
  });
  resetLayoutPreferencesCache();
  resetPageViewsForTest();
  logging.resetLogBufferForTest();
});

/** Wait until every queued layout step has run. */
const settle = () => patchLayoutPreferences("/p", {}).then(() => undefined, () => undefined);

describe("the page view choice of a file", () => {
  it("PGV-FR-WQTB, SNV-FR-08: it is off at first, and a stored choice is restored", async () => {
    stored = { filePageView: { "a.md": true } };
    expect(pageViewChosen("a.md")).toBe(false);
    await restorePageViews("/p");
    expect(pageViewChosen("a.md")).toBe(true);
    expect(pageViewChosen("b.md")).toBe(false);
  });

  it("PGV-FR-WQTB: a choice is stored beside the choices of other files", async () => {
    stored = { filePageView: { "a.md": true }, bottomPanelHeight: 200 };
    await restorePageViews("/p");
    choosePageView("b.md", true);
    choosePageView("a.md", false);
    await settle();
    expect(stored).toMatchObject({
      filePageView: { "a.md": false, "b.md": true },
      bottomPanelHeight: 200,
    });
  });

  it("PGV-FR-WQTB: another project does not take the choices of this one", async () => {
    await restorePageViews("/p");
    choosePageView("a.md", true);
    await settle();
    stored = {};
    await restorePageViews("/other");
    expect(pageViewChosen("a.md")).toBe(false);
  });

  it("PGV-FR-WQTB: a write that fails keeps the choice and logs a warning", async () => {
    const warn = vi.spyOn(logging, "logWarn");
    await restorePageViews("/p");
    failSave = true;
    choosePageView("a.md", true);
    await vi.waitFor(() => expect(warn).toHaveBeenCalledTimes(1));
    expect(pageViewChosen("a.md")).toBe(true);
  });
});
