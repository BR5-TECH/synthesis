/**
 * The Documents panel's state: the filter text and the expanded or collapsed
 * state of each folder (`../../specifications/ui/DPN-documents-panel.md`
 * DPN-FR-AREM).
 *
 * Held in a module-level store rather than in the panel for the reason the other
 * panels hold theirs above them: choosing another surface unmounts the panel
 * outright, and a change of the active worktree remounts the whole shell subtree.
 * Both must leave this state as it is.
 *
 * The state is kept per project. The filter text and the folders the user
 * toggled are saved in the project's layout record (`SNV-shell-navigation.md`
 * SNV-FR-RKWD), and restored the first time the panel reads them for that
 * project. A burst of changes is saved once, after a short pause.
 *
 * A folder that has never been toggled is not in the map, and a folder not in
 * the map starts expanded.
 *
 * While the filter holds text, the folders with a match render expanded. A
 * folder that the user closes in that time is closed for that filter text
 * only: the set of such folders is session memory, it is not saved, and it
 * starts empty again when the filter text changes.
 */
import { useEffect, useSyncExternalStore } from "react";

import { logDebug, logWarn } from "../logging";
import { loadLayoutPreferences, patchLayoutPreferences } from "./layoutPreferences";

/** What the panel renders from and mutates. */
export interface DocumentsPanelState {
  filter: string;
  setFilter: (text: string) => void;
  /** Whether the folder with this key is expanded when no filter forces it. */
  isExpanded: (folderKey: string) => boolean;
  setExpanded: (folderKey: string, expanded: boolean) => void;
  /** Whether the user closed this folder while the current filter text shows. */
  isFilterCollapsed: (folderKey: string) => boolean;
  setFilterCollapsed: (folderKey: string, collapsed: boolean) => void;
}

/**
 * How long a burst of changes is coalesced before one write: a run of
 * keystrokes in the filter, or several folders toggled in succession.
 */
export const DOCUMENTS_PANEL_SAVE_DELAY_MS = 300;

/** The panel state of one project. */
interface ProjectPanel {
  filter: string;
  toggled: Map<string, boolean>;
  filterCollapsed: Set<string>;
  /** The user changed the filter before the saved state arrived. */
  filterTouched: boolean;
  /** The read of the saved state, once it started. */
  restore: Promise<void> | null;
  /** A save waits for the pause of DPN-FR-AREM. */
  saveTimer: ReturnType<typeof setTimeout> | null;
  snapshot: DocumentsPanelState | null;
}

/**
 * The key of the panel state with no project. It is never read from or saved
 * to the layout record.
 */
const NO_PROJECT = "";

const panels = new Map<string, ProjectPanel>();
const listeners = new Set<() => void>();

function panelOf(projectKey: string): ProjectPanel {
  let panel = panels.get(projectKey);
  if (!panel) {
    panel = {
      filter: "",
      toggled: new Map(),
      filterCollapsed: new Set(),
      filterTouched: false,
      restore: null,
      saveTimer: null,
      snapshot: null,
    };
    panels.set(projectKey, panel);
  }
  return panel;
}

function changed(panel: ProjectPanel): void {
  panel.snapshot = null;
  for (const listener of [...listeners]) listener();
}

/**
 * DPN-FR-AREM: read the saved state of the project once. A field the user
 * changed before the read returned keeps the user's value.
 */
export function restoreDocumentsPanel(projectKey: string): Promise<void> {
  if (projectKey === NO_PROJECT) return Promise.resolve();
  const panel = panelOf(projectKey);
  panel.restore ??= loadLayoutPreferences(projectKey).then(
    (prefs) => {
      // A reset for a test dropped this project's state meanwhile.
      if (panels.get(projectKey) !== panel) return;
      const saved = prefs.documentsPanel;
      if (!saved) return;
      let applied = 0;
      if (!panel.filterTouched && typeof saved.filter === "string" && saved.filter !== panel.filter) {
        panel.filter = saved.filter;
        panel.filterCollapsed.clear();
        applied += 1;
      }
      for (const [folderKey, expanded] of Object.entries(saved.folders ?? {})) {
        if (typeof expanded !== "boolean" || panel.toggled.has(folderKey)) continue;
        panel.toggled.set(folderKey, expanded);
        applied += 1;
      }
      if (applied === 0) return;
      // DPN-FR-NQPS: counts alone, never the filter text or a folder.
      logDebug(["frontend"], "restored the documents panel state", {
        hasFilter: panel.filter.length > 0,
        folders: panel.toggled.size,
      });
      changed(panel);
    },
    (error: unknown) => {
      logWarn(["frontend"], "the documents panel state could not be read", {
        error: error instanceof Error ? error.name : typeof error,
      });
    },
  );
  return panel.restore;
}

/** DPN-FR-AREM: write the project's filter and toggled folders. Never rejects. */
function writePanel(projectKey: string, panel: ProjectPanel): Promise<void> {
  // The saved state is merged into memory first, and the write merges into
  // the stored state too: a read that failed must not make the write drop
  // what an earlier session saved.
  return restoreDocumentsPanel(projectKey)
    .then(() =>
      patchLayoutPreferences(projectKey, (base) => {
        const stored = base.documentsPanel;
        const storedFilter = typeof stored?.filter === "string" ? stored.filter : null;
        return {
          documentsPanel: {
            filter: panel.filterTouched ? panel.filter : (storedFilter ?? panel.filter),
            folders: { ...(stored?.folders ?? {}), ...Object.fromEntries(panel.toggled) },
          },
        };
      }),
    )
    .then(
      () => undefined,
      (error: unknown) => {
        // What the user chose stays on screen. Only the next session misses it.
        logWarn(["frontend"], "the documents panel state was not stored", {
          error: error instanceof Error ? error.name : typeof error,
        });
      },
    );
}

/** DPN-FR-AREM: save the project's filter and toggled folders after a pause. */
function scheduleSave(projectKey: string, panel: ProjectPanel): void {
  if (projectKey === NO_PROJECT) return;
  if (panel.saveTimer !== null) clearTimeout(panel.saveTimer);
  panel.saveTimer = setTimeout(() => {
    panel.saveTimer = null;
    void writePanel(projectKey, panel);
  }, DOCUMENTS_PANEL_SAVE_DELAY_MS);
}

/**
 * DPN-FR-AREM: write every save that still waits for its pause. The shell
 * calls this before a project close, a project switch and an exit, while the
 * project is still the active one. Never rejects.
 */
export function flushDocumentsPanelSave(): Promise<void> {
  const writes: Promise<void>[] = [];
  for (const [projectKey, panel] of panels) {
    if (panel.saveTimer === null) continue;
    clearTimeout(panel.saveTimer);
    panel.saveTimer = null;
    writes.push(writePanel(projectKey, panel));
  }
  return Promise.all(writes).then(() => undefined);
}

function read(projectKey: string): DocumentsPanelState {
  const panel = panelOf(projectKey);
  panel.snapshot ??= {
    filter: panel.filter,
    setFilter: (text) => {
      if (text === panel.filter) return;
      panel.filter = text;
      panel.filterTouched = true;
      panel.filterCollapsed.clear();
      changed(panel);
      scheduleSave(projectKey, panel);
    },
    isExpanded: (folderKey) => panel.toggled.get(folderKey) ?? true,
    setExpanded: (folderKey, expanded) => {
      if (panel.toggled.get(folderKey) === expanded) return;
      panel.toggled.set(folderKey, expanded);
      changed(panel);
      scheduleSave(projectKey, panel);
    },
    isFilterCollapsed: (folderKey) => panel.filterCollapsed.has(folderKey),
    setFilterCollapsed: (folderKey, collapsed) => {
      if (panel.filterCollapsed.has(folderKey) === collapsed) return;
      if (collapsed) panel.filterCollapsed.add(folderKey);
      else panel.filterCollapsed.delete(folderKey);
      changed(panel);
    },
  };
  return panel.snapshot;
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/**
 * The panel state of `projectKey`, or of no project when it is absent. The
 * first read for a project restores its saved state.
 */
export function useDocumentsPanelState(projectKey: string = NO_PROJECT): DocumentsPanelState {
  useEffect(() => {
    void restoreDocumentsPanel(projectKey);
  }, [projectKey]);
  return useSyncExternalStore(
    subscribe,
    () => read(projectKey),
    () => read(projectKey),
  );
}

/** Forget everything, as a relaunch does, and cancel every pending save. Tests only. */
export function resetDocumentsPanelStateForTest(): void {
  for (const panel of panels.values()) {
    if (panel.saveTimer !== null) clearTimeout(panel.saveTimer);
  }
  panels.clear();
  for (const listener of [...listeners]) listener();
}
