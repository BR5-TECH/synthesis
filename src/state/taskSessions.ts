import type { AttachmentInput } from "../types";
import type { FlushResult } from "./editSessions";
import { EditSessionStore } from "./editSessions";
import { onTaskPromptChanged } from "../events";
import { parseTaskDocKey, taskDocKey, taskTransport } from "./documentTransport";
import { rekeyDocumentScroll } from "./tabScroll";

/**
 * The per-task workspace state of every task touched in this application
 * session (`../../specifications/ui/NAW-new-artifact.md` NAW-FR-08, NAW-FR-10,
 * NAW-FR-12).
 *
 * Owned by the shell rather than by the New Artifact tab, for the same reason
 * `EditSessionStore` is: the workspace component is mounted only while its tab
 * is the active one, so state held inside it dies on every tab switch. Three
 * separate requirements depend on it outliving the component —
 *
 *  - NAW-FR-12: the task's own edit state belongs to the task, so reopening
 *    the tab returns the buffer, the mode and the undo history as they were;
 *  - NAW-FR-08: whether the History rail is shown belongs to the task, and
 *    survives the tab closing and reopening within the session;
 *  - NAW-FR-13 / NAW-FR-23 / NAW-FR-24: the shell must be able to *flush* a
 *    dirty task file before it tears anything down, which it cannot do for
 *    state it cannot reach.
 *
 * The *document* itself — buffer, dirty flag, editing mode, undo history, find
 * state — is not held here. It lives in `docs`, an ordinary `EditSessionStore`
 * over the task transport, because a task's prompt is edited in the Editor's
 * own surface and therefore carries the Editor's own retained edit state
 * (NAW-FR-11 / NAW-FR-12). This class holds only what is about the task rather
 * than about the document.
 *
 * Held in memory only and cleared when the project closes, exactly like the
 * artifact and Flow stores beside it.
 */

/** NAW-FR-LUYC: which find surface a task's tab shows (see `findSurface`). */
export type TaskFindSurface = "edit" | "readOnly" | "view" | null;

export interface TaskSession {
  taskId: string;
  /**
   * NAW-FR-06: the task-relative path of the prompt the workspace is showing.
   * Null until the record has been read, and for a task whose storage is not
   * the single prompt DRS-FR-11 requires (NAW-FR-41).
   */
  selected: string | null;
  /**
   * NAW-FR-08: whether the **History rail** is shown. Hidden is the default,
   * because a task is one prompt being written and the width belongs to the
   * writing.
   */
  railShown: boolean;
  /**
   * NAW-FR-25: where this session believes the task's **prompt** sits, as of
   * the last time the record was read.
   *
   * Held here rather than in the workspace because the workspace is mounted only
   * while its tab is the active one, and a rename made in the Tasks panel has
   * to move this session's keys whether or not anyone is looking at the task —
   * a buffer left under the old path is written back on the next flush, which
   * recreates the file the rename moved away from.
   */
  promptPath: string | null;
  /**
   * NAW-FR-15: what the author has typed into the floating composer.
   *
   * It belongs to the **task** rather than to the composer, so dismissing the
   * composer and reopening it returns what was typed — and so does closing the
   * tab and reopening the task within the session. It is not part of any task
   * file, contributes no match to the find panels, occupies no position in any
   * undo history, and is never persisted: it lives here and nowhere else, and
   * goes when the project closes.
   */
  composer: string;
  /**
   * NAW-FR-15 / NAW-FR-31: what the composer has queued but not yet posted.
   *
   * Held beside the typed body and on exactly the same terms — it belongs to the
   * task, so dismissing the composer and reopening it returns the strip, and so
   * does closing the tab and reopening the task within the session. Nothing has
   * been sent anywhere until the message is posted (CMT-FR-46), so this is a
   * queue and not a record of anything.
   *
   * Structurally the `PendingAttachment` the rail's composers hold, spelled out
   * here so this module depends on the wire types alone rather than on a
   * component.
   */
  composerAttachments: { input: AttachmentInput; name: string }[];
  /**
   * NAW-FR-57 / NAW-FR-59 / NAW-FR-LUYC: which find surface the tab shows, as
   * the tab knows it, so one rule decides the menu, the accelerator, and what
   * the surface accepts.
   *
   * - `"edit"`: the live prompt takes edits — Find and Find & Replace.
   * - `"readOnly"`: the live prompt of a task its graduation holds — the
   *   Editor's Find panel alone (EFR-FR-VSHV).
   * - `"view"`: a past version being read — the view Find panel (EFR-FR-SROU).
   * - `null`: nothing to search yet, or a task whose storage is not the single
   *   prompt (NAW-FR-41). This is the state until the workspace has mounted
   *   and read the task's record.
   */
  findSurface: TaskFindSurface;
}

export class TaskSessionStore {
  /**
   * NAW-FR-11 / NAW-FR-12: the task files' edit sessions, keyed by
   * `<taskId>/<task-relative path>`. An ordinary `EditSessionStore` — the same
   * one an Editor tab is a view onto — so a task's prompt gets the Editor's
   * retained buffer, dirty flag, mode, undo history and find state without a
   * second implementation of any of them.
   *
   * Built with `autoWrite` off: a prompt's rest-after-typing schedule is the
   * New Artifact tab's own (NAW-FR-13), because writing one also reports the
   * write in the tab and refreshes the task list. Two schedules over one buffer
   * would write it twice.
   */
  readonly docs = new EditSessionStore(taskTransport, false);

  private sessions = new Map<string, TaskSession>();
  private listeners = new Set<() => void>();
  private version = 0;

  constructor() {
    // The workspace and the shell both need to re-render when a task file goes
    // dirty or clean, and that transition is recorded on `docs`. Forwarding here
    // means a consumer subscribes to one store rather than remembering to
    // subscribe to two.
    this.docs.subscribe(() => this.notify());
  }

  /**
   * NAW-FR-RZHC: follow the files of the tasks. A join of the `synthesis` branch and an
   * answer about a conflict write into them, also while their tab is open.
   */
  watchFiles(): () => void {
    const pending = onTaskPromptChanged(({ taskId }) => {
      for (const key of this.docs.allIds()) {
        if (parseTaskDocKey(key).taskId === taskId) void this.docs.takeFile(key);
      }
    });
    return () => void pending.then((stop) => stop()).catch(() => undefined);
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getVersion = (): number => this.version;

  private notify(): void {
    this.version += 1;
    this.listeners.forEach((l) => l());
  }

  /** The store key of one file of one task. */
  key(taskId: string, path: string): string {
    return taskDocKey(taskId, path);
  }

  ensure(taskId: string): TaskSession {
    let session = this.sessions.get(taskId);
    if (!session) {
      session = {
        taskId,
        selected: null,
        railShown: false,
        promptPath: null,
        composer: "",
        composerAttachments: [],
        findSurface: null,
      };
      this.sessions.set(taskId, session);
    }
    return session;
  }

  get(taskId: string): TaskSession | undefined {
    return this.sessions.get(taskId);
  }

  /** NAW-FR-10: move the selection. */
  select(taskId: string, path: string | null): void {
    const session = this.ensure(taskId);
    if (session.selected === path) return;
    session.selected = path;
    this.notify();
  }

  /**
   * NAW-FR-25: record where the task's prompt sits, as the record last reported
   * it. Notifies nothing: it is bookkeeping for `followPrompt` rather than
   * anything a surface renders.
   */
  setPromptPath(taskId: string, path: string | null): void {
    this.ensure(taskId).promptPath = path;
  }

  /**
   * NAW-FR-25: follow the prompt of a task renamed somewhere else.
   *
   * Carries this session's keys — buffer, undo history, selection — from where
   * the file was to where it now is, and reports whether anything moved. Safe on
   * a task whose keys have already been carried: the two paths agree by then
   * and nothing happens.
   */
  followPrompt(taskId: string, promptPath: string | null): boolean {
    const session = this.ensure(taskId);
    const before = session.promptPath;
    session.promptPath = promptPath;
    if (before === null || promptPath === null || before === promptPath) return false;
    this.renamePath(taskId, before, promptPath);
    return true;
  }

  /**
   * NAW-FR-15: what is in the composer, per task. Invokes nothing and reaches
   * no integration — this is the whole of what typing into it does.
   */
  setComposer(taskId: string, text: string): void {
    const session = this.ensure(taskId);
    if (session.composer === text) return;
    session.composer = text;
    this.notify();
  }

  /**
   * NAW-FR-31: what the composer has queued, per task. Like the body above it
   * invokes nothing — a pending attachment reaches the backend only when the
   * message is posted (CMT-FR-46).
   */
  setComposerAttachments(
    taskId: string,
    pending: { input: AttachmentInput; name: string }[],
  ): void {
    const session = this.ensure(taskId);
    session.composerAttachments = pending;
    this.notify();
  }

  /**
   * NAW-FR-57 / NAW-FR-59 / NAW-FR-LUYC: record which find surface this task's
   * tab shows. Notifies only on a change, so a workspace that republishes the
   * same answer on every render costs the shell no re-render.
   */
  setFindSurface(taskId: string, surface: TaskFindSurface): void {
    const session = this.ensure(taskId);
    if (session.findSurface === surface) return;
    session.findSurface = surface;
    this.notify();
  }

  /** NAW-FR-LUYC: the find surface the task's tab last reported. */
  findSurface(taskId: string): TaskFindSurface {
    return this.sessions.get(taskId)?.findSurface ?? null;
  }

  /**
   * NAW-FR-57 / NAW-FR-LUYC: the edit session of this task's live prompt while
   * the Editor shows it — editable, or held read-only by graduation — and null
   * otherwise: a version being read, or a record that has not landed yet
   * (NAW-FR-09).
   *
   * This is the key the find panels' state hangs off (NAW-FR-12), which is what
   * the shell needs to route an accelerator without reaching into the tab.
   */
  searchTarget(taskId: string): string | null {
    const session = this.sessions.get(taskId);
    if (!session || session.selected === null) return null;
    if (session.findSurface !== "edit" && session.findSurface !== "readOnly") {
      return null;
    }
    return this.key(taskId, session.selected);
  }

  /** NAW-FR-08: show or hide the History rail, per task. */
  setRailShown(taskId: string, shown: boolean): void {
    const session = this.ensure(taskId);
    if (session.railShown === shown) return;
    session.railShown = shown;
    this.notify();
  }

  /**
   * NAW-FR-25: the task was renamed, which renames its prompt (DRS-FR-14), so
   * the edit state recorded under the old path names nothing.
   *
   * The state is carried to the new key rather than dropped: a rename is not a
   * reason to lose an unsaved buffer or an undo history. The match is on the
   * path or a `/`-terminated prefix of it and never a bare `startsWith`, so a
   * key for `DRS.md` never drags a sibling `DRS.md.bak` along.
   */
  renamePath(taskId: string, from: string, to: string): void {
    const session = this.ensure(taskId);
    const moves = (path: string) => path === from || path.startsWith(`${from}/`);
    const renamed = (key: string): string | null => {
      const prefix = `${taskId}/`;
      if (!key.startsWith(prefix)) return null;
      const path = key.slice(prefix.length);
      if (!moves(path)) return null;
      return this.key(taskId, to + path.slice(from.length));
    };
    for (const key of this.docs.allIds()) {
      const next = renamed(key);
      if (next !== null) this.docs.rekey(key, next);
    }
    // NAW-FR-IHDU: the renamed document keeps its scroll position too, also
    // when the author only read it and it holds no edit state.
    rekeyDocumentScroll(renamed);
    if (session.selected !== null && moves(session.selected)) {
      session.selected = to + session.selected.slice(from.length);
      this.notify();
    }
  }

  /** Whether this task's prompt holds unsaved changes. */
  isDirty(taskId: string): boolean {
    const prefix = `${taskId}/`;
    return this.docs.dirtyIds().some((key) => key.startsWith(prefix));
  }

  /** Task ids holding at least one unsaved file — the scope of a Save All. */
  dirtyIds(): string[] {
    const ids = new Set<string>();
    for (const key of this.docs.dirtyIds()) {
      const cut = key.indexOf("/");
      if (cut > 0) ids.add(key.slice(0, cut));
    }
    return [...ids];
  }

  /**
   * NAW-FR-13: write every pending file of this task. A task with nothing
   * dirty writes nothing and reports success, so a caller sweeping every task
   * need not check first.
   */
  async flush(taskId: string): Promise<FlushResult> {
    const prefix = `${taskId}/`;
    for (const key of this.docs.dirtyIds()) {
      if (!key.startsWith(prefix)) continue;
      const res = await this.docs.flush(key);
      // Reported against the task rather than the file, because the task is
      // what the shell can focus a tab on.
      if (!res.ok) return { ...res, artifactId: taskId };
    }
    return { ok: true };
  }

  /** NAW-FR-23 / NAW-FR-24: write every dirty task before a teardown. */
  async flushAll(): Promise<FlushResult> {
    for (const id of this.dirtyIds()) {
      const res = await this.flush(id);
      if (!res.ok) return res;
    }
    return { ok: true };
  }

  /** DRP-FR-12 / NAW-FR-20: the task is gone, so its session goes with it. */
  drop(taskId: string): void {
    const prefix = `${taskId}/`;
    for (const key of this.docs.allIds()) {
      if (key.startsWith(prefix)) this.docs.forget(key);
    }
    if (this.sessions.delete(taskId)) this.notify();
  }

  clear(): void {
    this.sessions.clear();
    this.docs.clear();
    this.notify();
  }
}
