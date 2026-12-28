/**
 * The New Artifact tab's lifecycle: opening a task in one, creating a task
 * that opens in one, following a rename, and dropping the tab when the task
 * itself is gone (NAW-new-artifact.md / DRP-tasks-panel.md).
 *
 * Plain closures over the shell's state rather than a hook: the task store and
 * the strip stay owned by `useShellSession`.
 */
import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import * as api from "../../api";
import { errorLogCode } from "../../errorLogCode";
import { logWarn } from "../../logging";
import { showTaskCreateFailed, showTaskOpenFailed } from "../../state/shellToasts";
import type { TaskSessionStore } from "../../state/taskSessions";
import { clearDiscussionSession } from "../../state/discussionSession";
import { invalidateTaskDiscussions } from "../../state/taskDiscussionInvalidation";
import type { NewTaskSeed, Tab } from "../../types";
import { neverEmpty } from "./tabRecords";

export interface TaskTabActionDeps {
  tasks: TaskSessionStore;
  /** The live strip, read to find the conversation tabs of a deleted task. */
  tabsRef: MutableRefObject<Tab[]>;
  setTabs: Dispatch<SetStateAction<Tab[]>>;
  setActiveTab: Dispatch<SetStateAction<string>>;
  activateTab: (id: string) => void;
  bumpTasks: () => void;
}

/** FLO-FR-NRBV: what a task creation for a Flow task answers. */
export type NamedTaskOutcome =
  | { ok: true; task: { id: string; name: string } }
  | { ok: false; error: string };

export interface TaskTabActions {
  openTask: (task: { id: string; name: string }) => void;
  createNamedTask: (name: string) => Promise<NamedTaskOutcome>;
  createTask: (
    seed?: NewTaskSeed,
    failureMessage?: string,
  ) => Promise<{ id: string; name: string } | null>;
  renameTaskTab: (taskId: string, name: string) => void;
  followTaskPrompt: (taskId: string) => Promise<void>;
  openTaskById: (taskId: string) => Promise<void>;
  dropTaskTab: (taskId: string) => void;
}

export function createTaskTabActions(
  deps: TaskTabActionDeps,
): TaskTabActions {
  const {
    tasks,
    tabsRef,
    setTabs,
    setActiveTab,
    activateTab,
    bumpTasks,
  } = deps;

  /**
   * NAW-FR-01 / NAW-FR-02 / TAB-FR-17: open a task in a New Artifact tab, or
   * jump focus to the tab already showing it. A task is not a file, so the tab
   * is keyed by the task's own id — which is what lets a task and an artifact
   * of the same name coexist in the strip.
   *
   * Opening it closes no overlay and is closed by none: a tab is not a floating
   * overlay (SNV-FR-56).
   */
  const openTask = (task: { id: string; name: string }) => {
    const id = `draft:${task.id}`;
    setTabs((ts) =>
      ts.some((t) => t.id === id)
        ? ts
        : [...ts, { id, label: task.name, kind: "draft", draftId: task.id }],
    );
    activateTab(id);
  };

  /**
   * NAW-FR-25: carry a task's session to wherever the rename just put its
   * prompt.
   *
   * Done here rather than in the New Artifact tab because the tab is mounted
   * only while it is the active one, and the session it would reconcile is
   * deliberately not: a task renamed from the Tasks panel while its tab sits
   * in the background would otherwise keep a dirty buffer keyed to the old path,
   * and the next flush — a Save All, a project close, a return to the tab —
   * writes it back, recreating the file the rename moved away from.
   *
   * Only tasks this session has actually opened are reconciled: a task with no
   * session holds no buffer to strand.
   */
  const followTaskPrompt = async (taskId: string) => {
    if (!tasks.get(taskId)) return;
    try {
      const record = await api.openTask(taskId);
      tasks.followPrompt(taskId, record.promptPath ?? null);
    } catch {
      // A task deleted or graduated between the rename and this read has no
      // session left to reconcile, and the tab is closing behind it.
    }
  };

  /**
   * DRS-FR-06: create a task and record its first file and its prompt, with
   * no tab opened. Throws the backend's refusal. The task is written to the
   * `synthesis` branch, so no main branch write is confirmed (DRP-FR-MKCP).
   */
  const createTaskRecord = async (
    seed: NewTaskSeed,
    name: string | null,
  ): Promise<{ id: string; name: string }> => {
    const created = await api.createTask({
      name,
      // DRS-FR-07: where the task is *filed*, and the only thing a creation
      // says about where anything goes. Where its specification lands is the
      // graduation agent's choice from the captured prompt (NAW-FR-19), so no
      // entry point seeds a destination. The Tasks panel's folder menu
      // supplies a folder; every other entry point supplies none and the
      // task is created at the tasks root.
      folder: seed.folder ?? null,
      // GRU-FR-WTWI: the run that a follow-up task remembers.
      followsRunId: seed.followsRunId,
    });
    // NAW-FR-06 / DRS-FR-06: a task is created holding one Markdown file, and
    // the tab opens on it — so the selection is recorded before the workspace
    // mounts rather than being rediscovered from a tree it has yet to load.
    tasks.select(created.task.id, created.file);
    // NAW-FR-25: where the task's name is bound, from the moment it exists.
    tasks.setPromptPath(created.task.id, created.task.promptPath ?? created.file);
    bumpTasks();
    return { id: created.task.id, name: created.task.name };
  };

  /**
   * NAW-FR-03 / DRP-FR-06 / DRP-FR-26: create a task and open it in a New
   * Artifact tab, made the active tab.
   *
   * The **Tasks panel** is the only entry point. The File menu's and the
   * Project context menu's **New Artifact** items open the typed-artifact window
   * instead (NTA-FR-14, SNV-FR-24, LCM-FR-08), which creates a project file and
   * reaches nothing here.
   *
   * Resolves the created task so the panel can put its row straight into
   * rename mode (DRP-FR-36), and `null` where the creation was refused — which
   * this reports itself, there being no row for the panel to name.
   */
  const createTask = async (
    seed: NewTaskSeed = {},
    failureMessage?: string,
  ): Promise<{ id: string; name: string } | null> => {
    try {
      const created = await createTaskRecord(seed, null);
      openTask(created);
      return created;
    } catch (e) {
      // DRS-FR-39: a malformed project-public store fails the creation with a
      // typed error rather than creating a task without the starting content
      // the project asked for — one of the ways this lands, and one nothing else
      // would say anything about.
      logWarn(["frontend"], "task creation failed", {
        folder: seed.folder ?? "",
        code: errorLogCode(e),
      });
      showTaskCreateFailed(failureMessage ?? String(e));
      return null;
    }
  };

  /**
   * FLO-FR-NRBV: create a task named after a Flow task. The Flow stores the
   * task's id and then opens the tab, so this opens none. A refusal is
   * returned, not shown: the Flow shows it on the item.
   */
  const createNamedTask = async (name: string): Promise<NamedTaskOutcome> => {
    try {
      return { ok: true, task: await createTaskRecord({}, name) };
    } catch (e) {
      logWarn(["frontend"], "task creation for a Flow item failed", { code: errorLogCode(e) });
      const message =
        e && typeof e === "object" && "message" in e ? String((e as { message: unknown }).message) : String(e);
      return { ok: false, error: message };
    }
  };

  /**
   * NAW-FR-04: the strip's label follows the task's name.
   *
   * NAW-FR-25: and the task moved, so the revision moves with it. A rename
   * carries the task's **prompt**, which an open New Artifact tab has to
   * follow — the strip's label alone would leave that tab's action row on the
   * old filename and its auto-save writing to it. The backend's
   * `"tasks changed"` event says the same thing; this says it without waiting
   * for the round trip, and a second bump costs one small record read.
   */
  const renameTaskTab = (taskId: string, name: string) => {
    setTabs((ts) =>
      ts.map((t) => (t.draftId === taskId ? { ...t, label: name } : t)),
    );
    bumpTasks();
    void followTaskPrompt(taskId);
  };

  /**
   * GRU-FR-RZDI: open a task in a New Artifact tab by **id** alone, so a task
   * renamed or moved since a run started is still the one that opens.
   *
   * The name is read from the record rather than supplied, which is the whole
   * point of the id route: a caller holding a run knows the task's id and knows
   * whatever name it had when the run began, and the latter may be stale.
   */
  const openTaskById = async (taskId: string) => {
    try {
      const record = await api.openTask(taskId);
      openTask({ id: record.id, name: record.name });
    } catch (e) {
      logWarn(["frontend"], "task could not be opened", { taskId, code: errorLogCode(e) });
      showTaskOpenFailed(String(e));
    }
  };

  /**
   * NAW-FR-24 / DRP-FR-12: the task is gone — graduated or deleted — so its tab
   * goes with it. Closed directly rather than through `closeTab`, which would
   * try to flush a task whose files no longer exist.
   */
  const dropTaskTab = (taskId: string) => {
    let remaining: Tab[] = [];
    /**
     * CVP-FR-51: deleting a task deletes its conversations outright, so every
     * conversation tab of one closes with it and its session state is dropped.
     * This is not the unavailable-owner state of CVP-FR-45: there is nothing
     * left to reach.
     */
    const ownsConversation = (t: Tab) =>
      t.kind === "conversation" &&
      t.ownerTarget?.kind === "draft" &&
      t.ownerTarget.draftId === taskId;
    for (const t of tabsRef.current.filter(ownsConversation)) {
      if (t.threadId) clearDiscussionSession(t.threadId);
    }
    setTabs((ts) => {
      remaining = neverEmpty(
        ts.filter((t) => t.draftId !== taskId && !ownsConversation(t)),
      );
      return remaining;
    });
    // SNV-FR-65: a removal, not an activation.
    setActiveTab((current) =>
      remaining.some((t) => t.id === current)
        ? current
        : remaining[remaining.length - 1].id,
    );
    // CMS-FR-39: the task's discussions went with it, so what is held about
    // them goes too — the unsent text, the reading position, the cached threads.
    invalidateTaskDiscussions(taskId);
    // The task is gone, so its retained selection and buffer go with it.
    tasks.drop(taskId);
    bumpTasks();
  };

  return {
    openTask,
    createTask,
    createNamedTask,
    renameTaskTab,
    followTaskPrompt,
    openTaskById,
    dropTaskTab,
  };
}
