import { afterEach, describe, expect, it, vi, beforeEach } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
const listenMock = vi.fn(async () => () => {});
vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...(args as [])),
}));

import { TaskSessionStore } from "./taskSessions";
import {
  documentSurface,
  holdTabScroll,
  resetTabScrollForTest,
  tabScrollOf,
} from "./tabScroll";
import { AUTOSAVE_DELAY_MS } from "./writeSchedule";
import { EditSessionStore } from "./editSessions";
import {
  artifactTransport,
  taskDocKey,
  taskTransport,
  parseTaskDocKey,
} from "./documentTransport";

/** Put an unsaved buffer into one task file's session. */
function edit(store: TaskSessionStore, taskId: string, path: string, body: string) {
  const key = store.key(taskId, path);
  store.docs.ensure(key).buffer = body;
  store.docs.update(key, { dirty: true });
  return key;
}

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockImplementation(async () => ({ checksum: "c" }));
  listenMock.mockClear();
});

describe("task document keys (documentTransport)", () => {
  it("round-trips a root file, a nested file, and a deeply nested one", () => {
    for (const [taskId, path] of [
      ["d1", "spec.md"],
      ["d1", "ui/NAW.md"],
      ["abc-123_XYZ", "a/b/c/d.md"],
    ] as const) {
      const key = taskDocKey(taskId, path);
      expect(parseTaskDocKey(key)).toEqual({ taskId, path });
    }
  });

  it("splits at the FIRST separator, so a nested path stays whole", () => {
    // A task id is a bare token of [A-Za-z0-9_-] (`is_valid_task_id` in
    // tasks.rs), so it holds no separator of its own — which is exactly what
    // makes the first `/` the boundary however deep the file sits. Splitting at
    // the last one would name the task `d1/ui` and the file `NAW.md`.
    expect(parseTaskDocKey("d1/ui/core/NAW.md")).toEqual({
      taskId: "d1",
      path: "ui/core/NAW.md",
    });
  });

  it("a key with no separator names no file, and does not throw", () => {
    // The backend's own validation is what should report this; taking down a
    // render instead would turn a bad id into a blank tab.
    expect(parseTaskDocKey("d1")).toEqual({ taskId: "d1", path: "" });
  });

  it("the task transport invokes the task operations, not the artifact ones", async () => {
    invokeMock.mockImplementation(async () => ({ body: "x", checksum: "c" }));
    await taskTransport.load(taskDocKey("d1", "ui/NAW.md"));
    expect(invokeMock).toHaveBeenCalledWith("load_task_file_contents", {
      id: "d1",
      path: "ui/NAW.md",
    });

    invokeMock.mockClear();
    await taskTransport.save(taskDocKey("d1", "ui/NAW.md"), "body");
    expect(invokeMock).toHaveBeenCalledWith("save_task_file_contents", {
      id: "d1",
      path: "ui/NAW.md",
      body: "body",
      base: null,
    });
  });

  it("only the artifact transport claims the external-change channel", () => {
    // EXC-FR-LKHZ watches artifacts; nothing watches `.synthesis/drafts/`, and the
    // ids in that event are project-relative paths.
    expect(artifactTransport.watchesExternalChanges).toBe(true);
    expect(taskTransport.watchesExternalChanges).toBe(false);
  });
});

describe("EditSessionStore over a non-watching transport", () => {
  it("registers no external-change listener at all", () => {
    const store = new EditSessionStore(taskTransport);

    const stop = store.watchExternalChanges();
    stop();

    // Delete the guard in `watchExternalChanges` and this fails: the task store
    // would subscribe, and an artifact's change carrying a matching id would
    // raise a blocking divergence modal over a task file.
    expect(listenMock).not.toHaveBeenCalled();
  });

  it("writes through its own transport", async () => {
    const store = new EditSessionStore(taskTransport);
    const key = taskDocKey("d1", "spec.md");
    store.ensure(key).buffer = "written";
    store.update(key, { dirty: true });

    await store.flush(key);

    expect(invokeMock).toHaveBeenCalledWith("save_task_file_contents", {
      id: "d1",
      path: "spec.md",
      body: "written",
      base: null,
    });
  });
});

describe("EditSessionStore.rekey / forget / allIds", () => {
  it("rekey carries the whole record to the new id", () => {
    const store = new EditSessionStore();
    store.adoptLoad("a.md", "loaded", "sum");
    const s = store.ensure("a.md");
    s.buffer = "unsaved";
    store.update("a.md", { dirty: true, mode: "text" });

    store.rekey("a.md", "b.md");

    expect(store.get("a.md")).toBeUndefined();
    const moved = store.get("b.md")!;
    expect(moved.artifactId).toBe("b.md");
    expect(moved.buffer).toBe("unsaved");
    expect(moved.dirty).toBe(true);
    expect(moved.mode).toBe("text");
    // The bytes on disk did not change, only where they are.
    expect(moved.baseline).toBe("sum");
    expect(store.dirtyIds()).toEqual(["b.md"]);
  });

  it("rekey onto itself changes nothing", () => {
    const store = new EditSessionStore();
    store.ensure("a.md").buffer = "kept";
    store.rekey("a.md", "a.md");
    expect(store.get("a.md")?.buffer).toBe("kept");
  });

  it("rekey of an id the store does not hold is a no-op", () => {
    const store = new EditSessionStore();
    store.rekey("missing.md", "b.md");
    expect(store.allIds()).toEqual([]);
  });

  it("forget drops a dirty record so no teardown writes it back", async () => {
    const store = new EditSessionStore();
    store.ensure("gone.md").buffer = "content";
    store.update("gone.md", { dirty: true });

    store.forget("gone.md");

    expect(store.get("gone.md")).toBeUndefined();
    expect(store.dirtyIds()).toEqual([]);
    await store.flushAll();
    expect(invokeMock).not.toHaveBeenCalled();
  });

  it("allIds reports every record, dirty or not", () => {
    const store = new EditSessionStore();
    store.ensure("a.md");
    store.ensure("b.md");
    expect(store.allIds().sort()).toEqual(["a.md", "b.md"]);
  });
});

describe("TaskSessionStore", () => {
  it("keeps the selection and the rail state per task", () => {
    const store = new TaskSessionStore();

    // NAW-FR-08: hidden is the default; NAW-FR-10: nothing is selected until a
    // file is.
    expect(store.ensure("d1").railShown).toBe(false);
    expect(store.ensure("d1").selected).toBeNull();

    store.setRailShown("d1", true);
    store.select("d1", "ui/NAW.md");

    expect(store.get("d1")).toMatchObject({
      railShown: true,
      selected: "ui/NAW.md",
    });
    // Another task is unaffected — the state belongs to the task, not to the
    // workspace component that happened to set it.
    expect(store.ensure("d2")).toMatchObject({
      railShown: false,
      selected: null,
    });
  });

  it("scopes dirtiness to the task, including one whose id is a prefix of another", () => {
    const store = new TaskSessionStore();
    edit(store, "d10", "a.md", "one");

    // Drop the trailing `/` from the prefix in `isDirty` and this reports d1 as
    // dirty on the strength of d10's buffer.
    expect(store.isDirty("d10")).toBe(true);
    expect(store.isDirty("d1")).toBe(false);
    expect(store.dirtyIds()).toEqual(["d10"]);
  });

  it("flushes only the named task's files", async () => {
    const store = new TaskSessionStore();
    edit(store, "d1", "a.md", "mine");
    edit(store, "d2", "b.md", "theirs");

    await store.flush("d1");

    const saved = invokeMock.mock.calls.filter(
      (c) => c[0] === "save_task_file_contents",
    );
    expect(saved).toHaveLength(1);
    expect(saved[0][1]).toMatchObject({ id: "d1", path: "a.md", body: "mine" });
    expect(store.isDirty("d2")).toBe(true);
  });

  it("writes every dirty file of a task, not just the selected one", async () => {
    const store = new TaskSessionStore();
    edit(store, "d1", "a.md", "one");
    edit(store, "d1", "ui/b.md", "two");
    store.select("d1", "a.md");

    await store.flush("d1");

    const paths = invokeMock.mock.calls
      .filter((c) => c[0] === "save_task_file_contents")
      .map((c) => (c[1] as { path: string }).path)
      .sort();
    expect(paths).toEqual(["a.md", "ui/b.md"]);
    expect(store.isDirty("d1")).toBe(false);
  });

  it("reports a failed write against the task, so the shell can focus its tab", async () => {
    const store = new TaskSessionStore();
    edit(store, "d1", "a.md", "unwritable");
    invokeMock.mockImplementation(async () => {
      throw "disk full";
    });

    const res = await store.flush("d1");

    expect(res.ok).toBe(false);
    // The task, not the file key — a tab is opened on a task.
    expect(res.artifactId).toBe("d1");
    expect(store.isDirty("d1")).toBe(true);
  });

  it("NAW-FR-13: an emptied task file is written rather than blocked", async () => {
    // A task is working material and is routinely emptied on the way to being
    // rewritten. The Editor's empty-save confirmation guards a *published*
    // artifact; raising it against an autosave would put a modal in front of an
    // author who did nothing but select all and start over — and the workspace
    // deliberately renders no Save control to answer it with.
    const store = new TaskSessionStore();
    const key = store.key("d1", "a.md");
    store.docs.adoptLoad(key, "had content", "sum");
    store.docs.ensure(key).buffer = "";
    store.docs.update(key, { dirty: true });

    const res = await store.flush("d1");

    expect(res.ok).toBe(true);
    expect(invokeMock).toHaveBeenCalledWith("save_task_file_contents", {
      id: "d1",
      path: "a.md",
      body: "",
      base: "had content",
    });
  });

  /**
   * NAW-FR-13: a task file's rest belongs to its New Artifact tab, which also
   * reports the write and refreshes the task list. If the document store armed
   * one of its own, one buffer would carry two schedules and be written twice.
   */
  it("NAW-FR-13: the document store arms no schedule of its own", async () => {
    const store = new TaskSessionStore();
    const key = store.key("d1", "a.md");
    edit(store, "d1", "a.md", "unsaved words");

    expect(store.docs.writes.enabled).toBe(false);
    expect(store.docs.hasPendingWrite(key)).toBe(false);
    await new Promise((r) => setTimeout(r, AUTOSAVE_DELAY_MS + 200));
    expect(invokeMock).not.toHaveBeenCalledWith(
      "save_task_file_contents",
      expect.anything(),
    );
    // The edit itself registered — only the schedule is the tab's.
    expect(store.docs.get(key)?.dirty).toBe(true);
  });

  describe("renamePath (NAW-FR-09)", () => {
    it("carries a renamed file's session and moves the selection with it", () => {
      const store = new TaskSessionStore();
      edit(store, "d1", "ui/NAW.md", "unsaved words");
      store.select("d1", "ui/NAW.md");

      store.renamePath("d1", "ui/NAW.md", "ui/NAW-new-artifact.md");

      expect(store.docs.get(store.key("d1", "ui/NAW.md"))).toBeUndefined();
      expect(store.docs.get(store.key("d1", "ui/NAW-new-artifact.md"))?.buffer).toBe(
        "unsaved words",
      );
      expect(store.get("d1")?.selected).toBe("ui/NAW-new-artifact.md");
    });

    afterEach(() => {
      resetTabScrollForTest();
    });

    it("NAW-FR-IHDU: a renamed file keeps its scroll position, also with no edit state, and a same-prefixed sibling keeps its own", () => {
      resetTabScrollForTest();
      const store = new TaskSessionStore();
      store.select("d1", "ui/NAW.md");
      const surface = (path: string) =>
        documentSurface(store.key("d1", path), "wysiwyg");
      holdTabScroll("draft:d1", surface("ui/NAW.md"), 640);
      holdTabScroll("draft:d1", surface("ui/NAW.md.bak"), 20);

      store.renamePath("d1", "ui/NAW.md", "ui/NAW-new-artifact.md");

      expect(store.docs.get(store.key("d1", "ui/NAW.md"))).toBeUndefined();
      expect(tabScrollOf("draft:d1", surface("ui/NAW-new-artifact.md"))).toBe(640);
      expect(tabScrollOf("draft:d1", surface("ui/NAW.md"))).toBe(0);
      expect(tabScrollOf("draft:d1", surface("ui/NAW.md.bak"))).toBe(20);
    });

    it("moves a renamed folder's whole subtree", () => {
      const store = new TaskSessionStore();
      edit(store, "d1", "ui/a.md", "one");
      edit(store, "d1", "ui/nested/b.md", "two");
      store.select("d1", "ui/nested/b.md");

      store.renamePath("d1", "ui", "surface");

      expect(store.docs.get(store.key("d1", "surface/a.md"))?.buffer).toBe("one");
      expect(store.docs.get(store.key("d1", "surface/nested/b.md"))?.buffer).toBe(
        "two",
      );
      expect(store.get("d1")?.selected).toBe("surface/nested/b.md");
    });

    it("leaves a same-prefixed sibling alone", () => {
      // Match on the path or a `/`-terminated prefix of it, never a bare
      // `startsWith`: replace the match with `path.startsWith(from)` and
      // `DRS.md.bak` is dragged along and loses its own buffer.
      const store = new TaskSessionStore();
      edit(store, "d1", "DRS.md", "renamed one");
      edit(store, "d1", "DRS.md.bak", "keep me");
      store.select("d1", "DRS.md.bak");

      store.renamePath("d1", "DRS.md", "DRS-task-storage.md");

      expect(store.docs.get(store.key("d1", "DRS.md.bak"))?.buffer).toBe("keep me");
      expect(store.get("d1")?.selected).toBe("DRS.md.bak");
    });

    it("touches no other task's sessions", () => {
      const store = new TaskSessionStore();
      edit(store, "d1", "a.md", "mine");
      edit(store, "d2", "a.md", "theirs");

      store.renamePath("d1", "a.md", "b.md");

      expect(store.docs.get(store.key("d2", "a.md"))?.buffer).toBe("theirs");
      expect(store.docs.get(store.key("d2", "b.md"))).toBeUndefined();
    });
  });

  describe("drop and clear", () => {
    it("drop removes the task's own state and every one of its file sessions", () => {
      const store = new TaskSessionStore();
      edit(store, "d1", "a.md", "one");
      edit(store, "d10", "a.md", "prefix twin");
      store.select("d1", "a.md");

      store.drop("d1");

      expect(store.get("d1")).toBeUndefined();
      expect(store.docs.get(store.key("d1", "a.md"))).toBeUndefined();
      // Drop the trailing `/` from the prefix and d10's buffer goes with it.
      expect(store.docs.get(store.key("d10", "a.md"))?.buffer).toBe("prefix twin");
    });

    it("clear discards everything, tasks and documents alike", () => {
      const store = new TaskSessionStore();
      edit(store, "d1", "a.md", "one");
      store.setRailShown("d1", true);

      store.clear();

      expect(store.get("d1")).toBeUndefined();
      expect(store.docs.allIds()).toEqual([]);
    });
  });

  it("notifies subscribers when a document goes dirty, not only on its own writes", () => {
    // The workspace and the shell both re-render on this store; the dirty
    // transition is recorded on `docs`, so it has to reach here.
    const store = new TaskSessionStore();
    const listener = vi.fn();
    store.subscribe(listener);

    edit(store, "d1", "a.md", "typed");

    expect(listener).toHaveBeenCalled();
  });
});

describe("the composer's text belongs to the task (NAW-FR-15)", () => {
  // Held here rather than in `NewArtifactWorkspace`, which unmounts on every
  // tab switch. The requirement is that dismissing the composer and reopening
  // it returns what was typed — and that closing the tab and reopening the
  // task within the session does too.
  it("survives the tab, is per task, and is never a task file", () => {
    const store = new TaskSessionStore();

    expect(store.ensure("d1").composer).toBe("");
    store.setComposer("d1", "rework the graduation part");
    store.setComposer("d2", "something else");

    expect(store.get("d1")?.composer).toBe("rework the graduation part");
    expect(store.get("d2")?.composer).toBe("something else");
    // It is not a document: nothing about it makes a file dirty or gives the
    // task something to flush.
    expect(store.docs.allIds()).toEqual([]);
    expect(store.isDirty("d1")).toBe(false);
    expect(store.dirtyIds()).toEqual([]);
  });

  it("notifies on a change and stays quiet on a rewrite of the same text", () => {
    const store = new TaskSessionStore();
    store.setComposer("d1", "typed");
    const listener = vi.fn();
    store.subscribe(listener);

    store.setComposer("d1", "typed");
    expect(listener).not.toHaveBeenCalled();

    store.setComposer("d1", "typed more");
    expect(listener).toHaveBeenCalled();
  });

  it("goes with the task, and with the project", () => {
    const store = new TaskSessionStore();
    store.setComposer("d1", "held for the session");

    store.drop("d1");
    expect(store.ensure("d1").composer).toBe("");

    store.setComposer("d2", "held for the session");
    store.clear();
    expect(store.ensure("d2").composer).toBe("");
  });

  it("holds the composer's pending attachments on exactly the same terms (NAW-FR-31)", () => {
    // CMT-FR-46: nothing has been sent anywhere while these are held, so this is
    // a queue rather than a record — and it belongs to the task, so dismissing
    // the composer and reopening it returns the strip.
    const store = new TaskSessionStore();
    const shot = {
      input: {
        kind: "inline" as const,
        mediaType: "image/png",
        filename: "chooser.png",
        data: "aGk=",
      },
      name: "chooser.png",
    };

    expect(store.ensure("d1").composerAttachments).toEqual([]);
    const listener = vi.fn();
    store.subscribe(listener);
    store.setComposerAttachments("d1", [shot]);
    expect(listener).toHaveBeenCalled();

    expect(store.get("d1")?.composerAttachments).toEqual([shot]);
    // Per task, and no more a document than the typed body is.
    expect(store.ensure("d2").composerAttachments).toEqual([]);
    expect(store.docs.allIds()).toEqual([]);
    expect(store.isDirty("d1")).toBe(false);

    // It goes with the task, and with the project.
    store.drop("d1");
    expect(store.ensure("d1").composerAttachments).toEqual([]);
    store.setComposerAttachments("d2", [shot]);
    store.clear();
    expect(store.ensure("d2").composerAttachments).toEqual([]);
  });
});

describe("the find surface of a task (NAW-FR-57, NAW-FR-59, NAW-FR-LUYC)", () => {
  it("NAW-FR-57, NAW-FR-LUYC: names the live prompt's session while the Editor shows it", () => {
    const store = new TaskSessionStore();

    // Nothing is searchable before the record has landed: there is no prompt
    // to search and no surface showing one.
    expect(store.findSurface("d1")).toBeNull();
    expect(store.searchTarget("d1")).toBeNull();

    store.select("d1", "Untitled.md");
    expect(store.searchTarget("d1")).toBeNull();

    // The tab reports the live prompt is showing and takes edits.
    store.setFindSurface("d1", "edit");
    expect(store.searchTarget("d1")).toBe(store.key("d1", "Untitled.md"));

    // NAW-FR-44 / EFR-FR-VSHV: a task its graduation holds still shows its
    // prompt in the Editor, which finds and does not replace.
    store.setFindSurface("d1", "readOnly");
    expect(store.findSurface("d1")).toBe("readOnly");
    expect(store.searchTarget("d1")).toBe(store.key("d1", "Untitled.md"));

    // NAW-FR-09 / EFR-FR-SROU: a version being read is a view, not a session.
    store.setFindSurface("d1", "view");
    expect(store.searchTarget("d1")).toBeNull();

    store.setFindSurface("d1", null);
    expect(store.searchTarget("d1")).toBeNull();
  });

  it("NAW-FR-57: is per task, notifies on a change alone, and goes with the task", () => {
    const store = new TaskSessionStore();
    store.select("d1", "Untitled.md");
    store.select("d2", "Other.md");
    store.setFindSurface("d1", "edit");

    // One task's answer says nothing about another's.
    expect(store.searchTarget("d2")).toBeNull();

    const listener = vi.fn();
    store.subscribe(listener);
    // Republishing the same answer costs the shell no re-render.
    store.setFindSurface("d1", "edit");
    expect(listener).not.toHaveBeenCalled();
    store.setFindSurface("d1", "view");
    expect(listener).toHaveBeenCalledTimes(1);

    store.setFindSurface("d1", "edit");
    store.drop("d1");
    expect(store.searchTarget("d1")).toBeNull();
    store.select("d2", "Other.md");
    store.setFindSurface("d2", "edit");
    store.clear();
    expect(store.searchTarget("d2")).toBeNull();
  });
});

describe("NAW-FR-RZHC, DRS-FR-VWNK: something else writes a task while its tab is open", () => {
  /** The file of the backend, which joins a save as the real one does for these texts. */
  let file: string;
  let tell: (event: { payload: unknown }) => void = () => undefined;
  const saves: unknown[] = [];
  const opened = async () => {
    const store = new TaskSessionStore();
    const key = store.key("d1", "a.md");
    await store.docs.reload(key);
    return { store, key, buffer: () => store.docs.get(key)?.buffer };
  };
  beforeEach(() => {
    file = "A\n\nB\n";
    saves.length = 0;
    listenMock.mockImplementation((async (name: string, handler: typeof tell) => {
      if (name === "task-prompt-changed") tell = handler;
      return () => undefined;
    }) as never);
    invokeMock.mockImplementation(async (cmd: string, args: { body: string; base: string | null }) => {
      if (cmd === "load_task_file_contents") return { body: file, checksum: file };
      if (cmd !== "save_task_file_contents") return undefined;
      saves.push({ body: args.body, base: args.base });
      const isJoined = args.base !== file && args.body !== file;
      file = isJoined ? args.body.replace("B\n", "B of Anna\n") : args.body;
      return { checksum: file, ...(isJoined ? { joined: true } : {}) };
    });
  });

  it("a tab with no unsaved edit shows the new text, and the echo of an own write changes nothing", async () => {
    const { store, key, buffer } = await opened();
    const stop = store.watchFiles();
    const seed = store.docs.get(key)?.seedToken;
    tell({ payload: { taskId: "d1", promptActivityAt: "1" } });
    await vi.waitFor(() => expect(invokeMock.mock.calls.filter(([cmd]) => cmd === "load_task_file_contents")).toHaveLength(2));
    expect(store.docs.get(key)?.seedToken).toBe(seed);
    file = "A\n\nB of Anna\n";
    tell({ payload: { taskId: "d2", promptActivityAt: "2" } });
    tell({ payload: { taskId: "d1", promptActivityAt: "2" } });
    await vi.waitFor(() => expect(buffer()).toBe(file));
    stop();
  });

  it("a tab with an unsaved edit keeps it, and its write brings both texts", async () => {
    const { store, key, buffer } = await opened();
    const stop = store.watchFiles();
    edit(store, "d1", "a.md", "Mine\n\nB\n");
    file = "A\n\nB of Anna\n";
    tell({ payload: { taskId: "d1", promptActivityAt: "2" } });
    await Promise.resolve();
    expect(buffer()).toBe("Mine\n\nB\n");
    expect(await store.docs.flush(key)).toEqual({ ok: true });
    expect(saves).toEqual([{ body: "Mine\n\nB\n", base: "A\n\nB\n" }]);
    expect([file, buffer()]).toEqual(["Mine\n\nB of Anna\n", "Mine\n\nB of Anna\n"]);
    // The next write comes from the joined text.
    edit(store, "d1", "a.md", "Mine 2\n\nB of Anna\n");
    await store.docs.flush(key);
    expect(saves[1]).toEqual({ body: "Mine 2\n\nB of Anna\n", base: "Mine\n\nB of Anna\n" });
    stop();
  });

  it("an edit that comes while the joined text is read is not lost", async () => {
    const { store, key, buffer } = await opened();
    edit(store, "d1", "a.md", "Mine\n\nB\n");
    file = "A\n\nB of Anna\n";
    const usual = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (cmd: string, args: never) => {
      if (cmd === "load_task_file_contents") edit(store, "d1", "a.md", "Mine, more\n\nB\n");
      return usual(cmd, args);
    });
    await store.docs.flush(key);
    expect(buffer()).toBe("Mine, more\n\nB\n");
    invokeMock.mockImplementation(usual);
    await store.docs.flush(key);
    expect(saves[1]).toEqual({ body: "Mine, more\n\nB\n", base: "Mine\n\nB\n" });
    expect(buffer()).toBe("Mine, more\n\nB of Anna\n");
  });

  it("text that comes while a write runs stays unsaved, and no change of the file takes it away", async () => {
    const { store, key, buffer } = await opened();
    const stop = store.watchFiles();
    edit(store, "d1", "a.md", "One\n\nB\n");
    const usual = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (cmd: string, args: never) => {
      if (cmd === "save_task_file_contents") edit(store, "d1", "a.md", "One two\n\nB\n");
      return usual(cmd, args);
    });
    await store.docs.flush(key);
    invokeMock.mockImplementation(usual);
    expect(store.docs.get(key)?.dirty).toBe(true);
    file = "One\n\nB of Anna\n";
    tell({ payload: { taskId: "d1", promptActivityAt: "3" } });
    await Promise.resolve();
    await store.docs.flush(key);
    expect([file, buffer()]).toEqual(["One two\n\nB of Anna\n", "One two\n\nB of Anna\n"]);
    stop();
  });
});
