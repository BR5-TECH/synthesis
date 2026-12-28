/**
 * SNV-FR-LMSB / SNV-FR-DXPS / SNV-FR-KVPO: what the Edit menu's Find and
 * Find & Replace reach on each kind of tab
 * (`../../../specifications/ui/SNV-shell-navigation.md`).
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (cmd: string) =>
    cmd === "append_log_records" ? undefined : Promise.reject(new Error(`unexpected ${cmd}`)),
  ),
}));

import { EditSessionStore } from "../../state/editSessions";
import { FlowSessionStore } from "../../state/flowSessions";
import { TaskSessionStore } from "../../state/taskSessions";
import { resetViewFindForTest, viewFindOf } from "../../state/viewFind";
import { documentReaderSessions } from "../../state/documentReader";
import type { Tab } from "../../types";
import {
  isSurfaceDocumentFindOpen,
  openSurfaceDocument,
  resetSurfaceDocumentForTest,
} from "../../state/surfaceDocument";
import { createSaveActions } from "./saveActions";

let sessions: EditSessionStore;
let tasks: TaskSessionStore;

beforeEach(() => {
  resetViewFindForTest();
  resetSurfaceDocumentForTest();
  for (const key of documentReaderSessions.allIds()) documentReaderSessions.forget(key);
  sessions = new EditSessionStore(undefined, false);
  tasks = new TaskSessionStore();
});

function actionsFor(tab: Tab | undefined) {
  return createSaveActions({
    activeSaveTab: tab,
    sessions,
    flows: new FlowSessionStore(),
    tasks,
    focusBlocker: () => {},
    focusTask: () => {},
  });
}

const tab = (fields: Partial<Tab>): Tab => ({ id: "tab-1", label: "x", ...fields }) as Tab;

describe("Find menu routing (SNV-FR-LMSB, SNV-FR-DXPS)", () => {
  it.each([
    ["taskPreview", { kind: "taskPreview", proposalId: "p-1" }],
    ["openspecChange", { kind: "openspecChange" }],
    ["diff", { kind: "diff" }],
  ] as const)(
    "SNV-FR-LMSB, SNV-FR-DXPS, EFR-FR-SOQM: a %s tab enables Find alone, and Find toggles its view Find panel",
    (_name, fields) => {
      const a = actionsFor(tab(fields as Partial<Tab>));
      expect(a.findEnabled).toBe(true);
      expect(a.findReplaceEnabled).toBe(false);

      a.requestFind("replace");
      expect(viewFindOf("tab-1").form).toBeNull();
      a.requestFind("find");
      expect(viewFindOf("tab-1").form).toBe("find");
      a.requestFind("find");
      expect(viewFindOf("tab-1").form).toBeNull();
    },
  );

  it.each([
    ["dashboard", undefined],
    ["flow", { kind: "flow", artifactId: "f.flow.json" }],
    ["map", { kind: "map" }],
    ["search", { kind: "search" }],
    ["conversation", { kind: "conversation" }],
    ["terminal", { kind: "terminal", terminalId: "t" }],
    ["pdf", { kind: "pdf", documentId: "d" }],
  ] as const)("SNV-FR-LMSB: a %s tab disables both items and opens nothing", (_name, fields) => {
    const a = actionsFor(fields ? tab(fields as Partial<Tab>) : tab({ id: "dashboard" }));
    expect(a.findEnabled).toBe(false);
    expect(a.findReplaceEnabled).toBe(false);
    a.requestFind("find");
    expect(viewFindOf("tab-1").form).toBeNull();
    expect(viewFindOf("dashboard").form).toBeNull();
  });

  it("SDV-FR-CWGF: while the document view is open, Find is for the view and not for the tab", () => {
    const a = actionsFor(tab({ kind: "editor", artifactId: "a.md" }));
    openSurfaceDocument({ surfaceId: "s", componentId: "root", title: "T", source: "x" }, null);
    a.requestFind("replace");
    expect(isSurfaceDocumentFindOpen()).toBe(false);
    a.requestFind("find");
    expect(isSurfaceDocumentFindOpen()).toBe(true);
    a.requestFind("find");
    expect(isSurfaceDocumentFindOpen()).toBe(false);
    expect(sessions.get("a.md")?.find.form ?? null).toBeNull();
  });

  it("SNV-FR-43, SNV-FR-DXPS, SNV-FR-KVPO: an Editor tab enables both, and each item opens its own panel", () => {
    const a = actionsFor(tab({ kind: "editor", artifactId: "a.md" }));
    expect(a.findEnabled).toBe(true);
    expect(a.findReplaceEnabled).toBe(true);
    a.requestFind("replace");
    expect(sessions.get("a.md")?.find.form).toBe("replace");
  });

  it("NAW-FR-LUYC, SNV-FR-DXPS: a task reading a past version routes to its view Find panel", () => {
    tasks.select("d1", "Untitled.md");
    tasks.setFindSurface("d1", "view");
    const a = actionsFor(tab({ kind: "draft", draftId: "d1" }));
    expect(a.findEnabled).toBe(true);
    expect(a.findReplaceEnabled).toBe(false);
    a.requestFind("find");
    expect(viewFindOf("tab-1").form).toBe("find");
    expect(tasks.docs.get(tasks.key("d1", "Untitled.md"))).toBeUndefined();
  });

  it("EFR-FR-VSHV, NAW-FR-LUYC: a task its graduation holds opens Find on its prompt and refuses Find & Replace", () => {
    tasks.select("d1", "Untitled.md");
    tasks.setFindSurface("d1", "readOnly");
    const key = tasks.key("d1", "Untitled.md");
    const a = actionsFor(tab({ kind: "draft", draftId: "d1" }));
    expect(a.findEnabled).toBe(true);
    expect(a.findReplaceEnabled).toBe(false);

    a.requestFind("replace");
    expect(tasks.docs.get(key)?.find.form ?? null).toBeNull();
    a.requestFind("find");
    expect(tasks.docs.get(key)?.find.form).toBe("find");
  });

  it("EFR-FR-VSHV: ⌘F closes the Find panel a read-only Editor shows for a held Find & Replace form", () => {
    tasks.select("d1", "Untitled.md");
    const key = tasks.key("d1", "Untitled.md");
    tasks.docs.setFind(key, { form: "replace" });
    tasks.setFindSurface("d1", "readOnly");
    actionsFor(tab({ kind: "draft", draftId: "d1" })).requestFind("find");
    expect(tasks.docs.get(key)?.find.form).toBeNull();
  });

  it("NAW-FR-57: a task whose prompt takes edits enables both items", () => {
    tasks.select("d1", "Untitled.md");
    tasks.setFindSurface("d1", "edit");
    const a = actionsFor(tab({ kind: "draft", draftId: "d1" }));
    expect(a.findEnabled).toBe(true);
    expect(a.findReplaceEnabled).toBe(true);
  });

  it("NAW-FR-57: a task with nothing to search disables both items", () => {
    tasks.select("d1", "Untitled.md");
    tasks.setFindSurface("d1", null);
    const a = actionsFor(tab({ kind: "draft", draftId: "d1" }));
    expect(a.findEnabled).toBe(false);
    expect(a.findReplaceEnabled).toBe(false);
  });

  it("DTV-FR-THOH, EFR-FR-VSHV, SNV-FR-DXPS: a Document tab opens the Find panel of its reader and refuses Find & Replace", () => {
    documentReaderSessions.adoptLoad("doc-1.md", "# A", "r1");
    const a = actionsFor(tab({ kind: "document", documentId: "doc-1" }));
    expect(a.findEnabled).toBe(true);
    expect(a.findReplaceEnabled).toBe(false);

    a.requestFind("replace");
    expect(documentReaderSessions.get("doc-1.md")?.find.form ?? null).toBeNull();
    a.requestFind("find");
    expect(documentReaderSessions.get("doc-1.md")?.find.form).toBe("find");
    expect(viewFindOf("tab-1").form).toBeNull();
    a.requestFind("find");
    expect(documentReaderSessions.get("doc-1.md")?.find.form).toBeNull();
  });

  it("DTV-FR-THOH: a Document tab whose text is not loaded opens nothing", () => {
    const a = actionsFor(tab({ kind: "document", documentId: "doc-2" }));
    a.requestFind("find");
    expect(documentReaderSessions.allIds()).toEqual([]);
    expect(viewFindOf("tab-1").form).toBeNull();
  });
});
