/**
 * TAB-FR-WQPN: the save of the open project's tab strip.
 *
 * The shell binds a source — a function that reads the strip as it stands —
 * once the restore of TAB-FR-HRVA has landed, so the fresh Dashboard strip
 * of an open never overwrites the saved one. Each change of the strip asks for
 * a save after a short delay, and a project close, a project switch, and an
 * exit flush the save at once (`lifecycleActions.ts`). The source is read at
 * write time, so a flush also carries scroll offsets that changed with no
 * change of the strip.
 *
 * Writes run one at a time, and a record equal to the last one written is not
 * written again.
 */
import * as api from "../api";
import { logWarn } from "../logging";
import type { WorkspaceState } from "../types";

/** The delay between the last change of the strip and its save. */
export const WORKSPACE_SAVE_DELAY_MS = 500;

let boundKey: string | null = null;
let source: (() => WorkspaceState) | null = null;
let timer: ReturnType<typeof setTimeout> | null = null;
let lastWritten: string | null = null;
let chain: Promise<void> = Promise.resolve();
/**
 * Set by the flush of a teardown that goes on. Until the project changes or
 * the shell releases it, no save is written: the backend can open another
 * project before React unbinds this one, and `save_workspace_state` writes to
 * the project the backend has open.
 */
let held = false;

function cancelTimer(): void {
  if (timer !== null) clearTimeout(timer);
  timer = null;
}

/**
 * Name the project whose strip `read` gives, or unbind with `null`. A change
 * of project drops a save not yet written: it described the strip of a
 * project the shell no longer shows.
 */
export function bindWorkspaceSource(
  projectKey: string | null,
  read: (() => WorkspaceState) | null,
): void {
  if (projectKey !== boundKey) {
    cancelTimer();
    lastWritten = null;
    held = false;
  }
  boundKey = projectKey;
  source = projectKey === null ? null : read;
}

function write(): Promise<void> {
  const key = boundKey;
  const read = source;
  if (key === null || read === null) return chain;
  const run = async () => {
    // The project may have changed while this write waited for the one before.
    if (boundKey !== key) return;
    let tabs = 0;
    try {
      const state = read();
      tabs = state.tabs.length;
      const signature = JSON.stringify(state);
      if (signature === lastWritten) return;
      await api.saveWorkspaceState(state);
      if (boundKey === key) lastWritten = signature;
    } catch (e) {
      logWarn(["frontend"], "tab strip save failed", {
        error: e instanceof Error ? e.message : String(e),
        tabs,
        rule: "TAB-FR-WQPN",
      });
    }
  };
  chain = chain.then(run, run);
  return chain;
}

/** TAB-FR-WQPN: save the strip after the delay, once the strip is quiet. */
export function scheduleWorkspaceSave(): void {
  if (boundKey === null || source === null || held) return;
  cancelTimer();
  timer = setTimeout(() => {
    timer = null;
    void write();
  }, WORKSPACE_SAVE_DELAY_MS);
}

/**
 * TAB-FR-WQPN: write the strip now. Called before a project close, a project
 * switch, and an exit. Never rejects: a failed save is logged and never
 * holds the teardown back.
 *
 * With `hold`, no save is written after this one until the bound project
 * changes or `releaseWorkspaceSave` is called.
 */
export function flushWorkspaceSave(options: { hold?: boolean } = {}): Promise<void> {
  cancelTimer();
  const written = write();
  if (options.hold && boundKey !== null) held = true;
  return written;
}

/**
 * Let saves run again after a held flush, for a teardown that did not change
 * the project (a worktree switch, a cancelled exit). The strip is saved after
 * the delay.
 */
export function releaseWorkspaceSave(): void {
  if (!held) return;
  held = false;
  scheduleWorkspaceSave();
}

/** Tests only. */
export function resetWorkspaceSaveForTest(): void {
  cancelTimer();
  boundKey = null;
  source = null;
  lastWritten = null;
  chain = Promise.resolve();
  held = false;
}
