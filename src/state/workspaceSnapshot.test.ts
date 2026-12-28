import { beforeEach, describe, expect, it } from "vitest";
import type { Tab, WorkspaceState } from "../types";
import { DASHBOARD_TAB, SPEC_MAP_TAB } from "../hooks/shell/tabRecords";
import { holdTabScroll, resetTabScrollForTest, tabScrollOf } from "./tabScroll";
import { parseStrip, parseTab, seedRestoredScroll, serializeStrip } from "./workspaceSnapshot";

const editor: Tab = { id: "art:docs/a.md", label: "a.md", kind: "editor", artifactId: "docs/a.md", type: "spec", dirty: true };
const diff: Tab = {
  id: "diff:uncommitted:docs/a.md",
  label: "Diff: a.md",
  kind: "diff",
  artifactId: "docs/a.md",
  diff: { path: "docs/a.md", name: "a.md", scope: { kind: "staged" }, comparisonLabel: "Uncommitted" } as Tab["diff"],
};
const change: Tab = {
  id: "openspec:stream:s1:add-x",
  label: "add-x",
  kind: "openspecChange",
  openspecChange: { location: { kind: "stream", streamId: "s1" }, name: "add-x", file: "proposal.md", openSeq: 2 },
};
const preview: Tab = { id: "task-preview:p1", label: "Preview", kind: "taskPreview", proposalId: "p1" };

beforeEach(() => {
  resetTabScrollForTest();
});

describe("serializeStrip", () => {
  it("TAB-FR-WQPN: saves each tab in strip order with its pin, label and active tab", () => {
    const state = serializeStrip([DASHBOARD_TAB, editor, SPEC_MAP_TAB], "art:docs/a.md", new Set(["art:docs/a.md"]));
    expect(state.version).toBe(1);
    expect(state.activeTab).toBe("art:docs/a.md");
    expect(state.tabs.map((t) => [t.id, t.kind, t.label, t.pinned])).toEqual([
      ["dashboard", "", "Dashboard", false],
      ["art:docs/a.md", "editor", "a.md", true],
      ["map:specifications", "map", "Map", false],
    ]);
  });

  it("TAB-FR-WQPN: never saves a task preview tab, nor the derived dirty flag", () => {
    const state = serializeStrip([editor, preview], "task-preview:p1", new Set());
    expect(state.tabs.map((t) => t.id)).toEqual(["art:docs/a.md"]);
    expect(JSON.parse(state.tabs[0].data)).toEqual({ artifactId: "docs/a.md", type: "spec" });
  });

  it("TAB-FR-WQPN: saves the scroll offsets of a tab with a NUL in no key", () => {
    holdTabScroll(editor.id, "docs/a.md\u0000wysiwyg", 320);
    holdTabScroll(editor.id, "zero", 0);
    const state = serializeStrip([editor], editor.id, new Set());
    const keys = Object.keys(state.tabs[0].scroll);
    expect(keys).toHaveLength(1);
    expect(keys[0]).not.toContain("\u0000");
    expect(Object.values(state.tabs[0].scroll)).toEqual([320]);
  });
});

describe("parseStrip", () => {
  it("TAB-FR-HRVA: a saved strip reads back as the same tabs, pins and scroll offsets", () => {
    holdTabScroll(editor.id, "docs/a.md\u0000wysiwyg", 320);
    const saved = serializeStrip([DASHBOARD_TAB, editor, diff, change, SPEC_MAP_TAB], diff.id, new Set([diff.id]));
    resetTabScrollForTest();
    const parsed = parseStrip(saved);
    const { dirty: _dirty, ...editorWithoutDirty } = editor;
    expect(parsed.map((p) => p.tab)).toEqual([DASHBOARD_TAB, editorWithoutDirty, diff, change, SPEC_MAP_TAB]);
    expect(parsed.map((p) => p.pinned)).toEqual([false, false, true, false, false]);
    seedRestoredScroll(parsed);
    expect(tabScrollOf(editor.id, "docs/a.md\u0000wysiwyg")).toBe(320);
  });

  it("TAB-FR-HRVA: drops a tab with corrupt data, a tab missing the fields of its kind, an unknown kind, and a repeated id", () => {
    const good = serializeStrip([editor], editor.id, new Set()).tabs[0];
    const state: WorkspaceState = {
      version: 1,
      activeTab: editor.id,
      tabs: [
        { ...good, data: "{not json" },
        { id: "doc:1", kind: "document", label: "d", pinned: false, data: "{}", scroll: {} },
        { id: "x", kind: "no-such-kind", label: "x", pinned: false, data: "{}", scroll: {} },
        { id: "task-preview:p", kind: "taskPreview", label: "p", pinned: false, data: '{"proposalId":"p"}', scroll: {} },
        good,
        good,
      ],
    };
    expect(parseStrip(state).map((p) => p.tab.id)).toEqual([editor.id]);
  });

  it("TAB-FR-HRVA: a missing or malformed record gives no tab", () => {
    expect(parseStrip(null)).toEqual([]);
    expect(parseStrip({ version: 1, activeTab: "", tabs: "nope" } as unknown as WorkspaceState)).toEqual([]);
  });

  it("TAB-FR-HRVA: reads every restorable kind, and a map tab only under its own id", () => {
    const kinds: Tab[] = [
      { id: "search:literal:x", label: "x", kind: "search", search: { query: "x", mode: "smart_case" } as Tab["search"] },
      { id: "draft:d1", label: "D", kind: "draft", draftId: "d1" },
      { id: "conv:t1", label: "C", kind: "conversation", threadId: "t1" },
      { id: "doc:1", label: "Doc", kind: "document", documentId: "doc-1" },
      { id: "doc:2", label: "Pdf", kind: "pdf", documentId: "doc-2" },
      { id: "terminal:t", label: "T", kind: "terminal", terminalId: "t" },
      { id: "art:f.flow", label: "f", kind: "flow", artifactId: "f.flow" },
    ];
    const parsed = parseStrip(serializeStrip(kinds, "x", new Set()));
    expect(parsed.map((p) => p.tab)).toEqual(kinds);
    // PVC-FR-ODXM: the text that an earlier build saved.
    const saved = { label: "S", pinned: false, scroll: {} };
    expect(parseTab({ ...saved, id: "draft:d1", kind: "draft", data: '{"draftId":"d1"}' })?.tab.draftId).toBe("d1");
    const feature = '{"factory":{"kind":"change_request","itemId":"f1"}}';
    expect(parseTab({ ...saved, id: "factory:change-request:f1", kind: "factory", data: feature })?.tab.factory).toEqual({
      kind: "change_request",
      itemId: "f1",
    });
    expect(parseTab({ id: "map:other", kind: "map", label: "Map", pinned: false, data: "{}", scroll: {} })).toBeNull();
  });
});
