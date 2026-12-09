import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Tab, WorkspaceState } from "../types";
import { flushLogs, resetLogBufferForTest } from "../logging";
import { DASHBOARD_TAB, SPEC_MAP_TAB } from "../hooks/shell/tabRecords";
import { STRIP_UNREADABLE, loadRestorableStrip, type RestoredStrip } from "./workspaceRestore";

/** The restored strip, for a read that succeeded. */
async function restore(): Promise<RestoredStrip | null> {
  const result = await loadRestorableStrip();
  if (result === STRIP_UNREADABLE) throw new Error("the read failed");
  return result;
}
import { serializeStrip } from "./workspaceSnapshot";
import { resetTabScrollForTest } from "./tabScroll";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const T = {
  fileKept: { id: "art:a.md", label: "a.md", kind: "editor", artifactId: "a.md" } as Tab,
  fileGone: { id: "art:gone.md", label: "gone.md", kind: "editor", artifactId: "gone.md" } as Tab,
  flowGone: { id: "art:x.flow", label: "x", kind: "flow", artifactId: "x.flow" } as Tab,
  draftKept: { id: "draft:d1", label: "D1", kind: "draft", draftId: "d1" } as Tab,
  draftGone: { id: "draft:d9", label: "D9", kind: "draft", draftId: "d9" } as Tab,
  docGone: { id: "doc:old", label: "Old", kind: "pdf", documentId: "doc-old" } as Tab,
  docKept: { id: "doc:new", label: "New", kind: "document", documentId: "doc-new" } as Tab,
  changeGone: {
    id: "openspec:stream:s9:c",
    label: "c",
    kind: "openspecChange",
    openspecChange: { location: { kind: "stream", streamId: "s9" }, name: "c", file: "proposal.md", openSeq: 0 },
  } as Tab,
  changeHere: {
    id: "openspec:worktree:c",
    label: "c",
    kind: "openspecChange",
    openspecChange: { location: { kind: "active_worktree" }, name: "c", file: "proposal.md", openSeq: 0 },
  } as Tab,
  terminalGone: { id: "terminal:t9", label: "T", kind: "terminal", terminalId: "t9" } as Tab,
  noteGone: { id: "conv:n9", label: "N", kind: "conversation", noteId: "n9" } as Tab,
  thread: { id: "conv:t1", label: "C", kind: "conversation", threadId: "t1" } as Tab,
  diff: {
    id: "diff:u:gone.md",
    label: "Diff",
    kind: "diff",
    artifactId: "gone.md",
    diff: { path: "gone.md", name: "gone.md", scope: { kind: "staged" }, comparisonLabel: "U" },
  } as Tab,
};

let stored: WorkspaceState | null;
let logs: Array<{ level: string; message: string; fields?: Record<string, unknown> }>;
let failing: Set<string>;
let calls: string[];

function routes(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  calls.push(cmd);
  if (cmd === "append_log_records") {
    logs.push(...((args?.records as typeof logs) ?? []));
    return Promise.resolve();
  }
  if (failing.has(cmd)) return Promise.reject(new Error("boom"));
  switch (cmd) {
    case "load_workspace_state":
      return Promise.resolve(stored);
    case "check_paths_exist":
      return Promise.resolve((args?.paths as string[]).map((p) => p === "a.md"));
    case "list_drafts":
      return Promise.resolve({ folders: [], drafts: [{ id: "d1" }] });
    case "list_documents":
      return Promise.resolve({ sources: [], documents: [{ id: "doc-new" }] });
    case "list_work_streams":
      return Promise.resolve([{ stream: { id: "s1" } }]);
    case "list_terminals":
      return Promise.resolve([{ id: "t1" }]);
    case "list_all_notes":
      return Promise.resolve([{ note: { id: "n1" } }]);
    default:
      return Promise.reject(new Error(`unexpected command ${cmd}`));
  }
}

beforeEach(() => {
  stored = null;
  logs = [];
  calls = [];
  failing = new Set();
  resetLogBufferForTest();
  resetTabScrollForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation(routes);
});

afterEach(() => {
  resetLogBufferForTest();
});

const save = (tabs: Tab[], active: string, pinned: string[] = []) => {
  stored = serializeStrip(tabs, active, new Set(pinned));
};

describe("loadRestorableStrip", () => {
  it("TAB-FR-HRVA, OVW-FR-04: nothing saved restores nothing, and a failed read says so", async () => {
    expect(await loadRestorableStrip()).toBeNull();
    failing.add("load_workspace_state");
    expect(await loadRestorableStrip()).toBe(STRIP_UNREADABLE);
  });

  it("TAB-FR-MDKC: drops each tab whose target is gone and keeps the others, in order", async () => {
    const all = Object.values(T);
    save([DASHBOARD_TAB, ...all, SPEC_MAP_TAB], T.fileKept.id);
    const restored = await restore();
    expect(restored?.tabs.map((p) => p.tab.id)).toEqual([
      "dashboard",
      T.fileKept.id,
      T.draftKept.id,
      T.docKept.id,
      T.changeHere.id,
      T.thread.id,
      T.diff.id,
      SPEC_MAP_TAB.id,
    ]);
    expect(restored?.activeTab).toBe(T.fileKept.id);
  });

  it("TAB-FR-MDKC: checks each kind with one call, and not at all when no tab needs it", async () => {
    save([T.fileKept, T.fileGone, T.thread], T.thread.id);
    await loadRestorableStrip();
    expect(calls.filter((c) => c === "check_paths_exist")).toHaveLength(1);
    expect(calls).not.toContain("list_drafts");
    expect(calls).not.toContain("list_all_notes");
  });

  it("TAB-FR-MDKC: a check that fails keeps the tabs it could not check", async () => {
    failing.add("list_drafts");
    save([T.draftGone, T.fileGone], T.draftGone.id);
    const restored = await restore();
    expect(restored?.tabs.map((p) => p.tab.id)).toEqual([T.draftGone.id]);
  });

  it("TAB-FR-BYTE: an active tab that was dropped gives way to the last restored tab", async () => {
    save([T.fileKept, T.draftKept, T.fileGone], T.fileGone.id);
    expect((await restore())?.activeTab).toBe(T.draftKept.id);
  });

  it("TAB-FR-HRVA: a strip whose every tab is gone restores nothing", async () => {
    save([T.fileGone, T.terminalGone], T.fileGone.id);
    expect(await loadRestorableStrip()).toBeNull();
  });

  it("TAB-FR-35, TAB-FR-HRVA: pins come back with their tabs", async () => {
    save([T.fileKept, T.draftKept], T.fileKept.id, [T.draftKept.id]);
    const restored = await restore();
    expect(restored?.tabs.map((p) => p.pinned)).toEqual([false, true]);
  });

  it("TAB-FR-NZEF: each dropped tab logs one DEBUG record with its kind and rule, and no path or label", async () => {
    save([T.fileGone, T.draftGone, T.fileKept], T.fileKept.id);
    await loadRestorableStrip();
    flushLogs();
    await vi.waitFor(() => expect(logs.some((r) => r.message.includes("dropped"))).toBe(true));
    const dropped = logs.filter((r) => r.message.includes("dropped"));
    expect(dropped).toHaveLength(2);
    for (const record of dropped) {
      expect(record.level.toLowerCase()).toBe("debug");
      expect(record.fields?.rule).toBe("TAB-FR-MDKC");
      const text = JSON.stringify(record);
      expect(text).not.toContain("gone.md");
      expect(text).not.toContain("D9");
    }
    expect(dropped.map((r) => r.fields?.kind).sort()).toEqual(["draft", "editor"]);
  });
});
