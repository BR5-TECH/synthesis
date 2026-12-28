/** The shell routes of the History viewer (`HVW-history-viewer.md`). */
import { beforeEach, expect, it, vi } from "vitest";

import { resetLogBufferForTest } from "../../logging";
import type { EditSessionStore } from "../../state/editSessions";
import type { FlowSessionStore } from "../../state/flowSessions";
import { WRITE_CANCELLED } from "../../state/mainBranchWrite";
import type { Tab } from "../../types";
import { createVersionActions } from "./versionActions";

const mocks = vi.hoisted(() => ({ restore: vi.fn(), run: vi.fn() }));
vi.mock("../../api", () => ({ restoreVersion: mocks.restore }));
vi.mock("../../state/mainBranchWrite", async (original) => ({
  ...(await original<object>()),
  runMainBranchWrite: mocks.run,
}));

const TARGET = { entityId: "docs/a.md", name: "a.md", hash: "2".repeat(40), shortHash: "2222222" };
const MADE = { commitId: "f".repeat(40), shortId: "fffffff" };

let steps: string[];
let tabs: Tab[];
let dirty: boolean;

function actions() {
  const sessions = {
    has: () => true,
    get: () => ({ dirty }),
    quiesce: async () => void steps.push("quiesce"),
    unquiesce: () => void steps.push("unquiesce"),
    resetRestored: async () => void steps.push("reset"),
  };
  const flows = { get: () => undefined };
  return createVersionActions({
    setTabs: (update) => void (tabs = update(tabs)),
    activateTab: (id) => void steps.push(`activate ${id}`),
    sessions: sessions as unknown as EditSessionStore,
    flows: flows as unknown as FlowSessionStore,
  });
}

beforeEach(() => {
  resetLogBufferForTest();
  steps = [];
  tabs = [];
  dirty = false;
  mocks.restore.mockReset().mockImplementation(async () => {
    steps.push("restore");
    return MADE;
  });
  mocks.run.mockReset().mockImplementation((_write: string, invoke: () => Promise<unknown>) => invoke());
});

it("HVW-FR-02, HVW-FR-03: one tab for each version, and a second open gives it the focus", () => {
  const { openVersion } = actions();
  openVersion(TARGET);
  openVersion(TARGET);
  openVersion({ ...TARGET, hash: "3".repeat(40), shortHash: "3333333" });
  expect(tabs.map((tab) => tab.label)).toEqual(["History: a.md @ 2222222", "History: a.md @ 3333333"]);
  expect(tabs[0].artifactId).toBeUndefined();
  expect(steps[1]).toBe(`activate ${tabs[0].id}`);
});

it("HVW-FR-SPVG, HVW-FR-HCRA: the open file reads the restored content after the guarded write", async () => {
  await expect(actions().restoreVersion(TARGET)).resolves.toEqual(MADE);
  expect(mocks.run.mock.calls[0][0]).toBe("restore_version");
  expect(mocks.restore).toHaveBeenCalledWith("docs/a.md", TARGET.hash);
  expect(steps).toEqual(["quiesce", "restore", "reset"]);
});

it("HVW-FR-SPVG: a cancelled or a refused write lets the file be edited again", async () => {
  mocks.run.mockResolvedValueOnce(WRITE_CANCELLED);
  await expect(actions().restoreVersion(TARGET)).resolves.toBeNull();
  mocks.run.mockRejectedValueOnce("uncommitted_changes");
  await expect(actions().restoreVersion(TARGET)).rejects.toBe("uncommitted_changes");
  expect(steps).toEqual(["quiesce", "unquiesce", "quiesce", "unquiesce"]);
});

it("HVW-FR-XOFN: an edit that is not saved stops the restore before it starts", async () => {
  dirty = true;
  await expect(actions().restoreVersion(TARGET)).rejects.toThrow("unsaved_edit");
  expect(steps).toEqual([]);
});
