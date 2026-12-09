/**
 * TAB-FR-WQPN / TAB-FR-HRVA / TAB-FR-BYTE: save the tab strip of the open
 * project and restore it when the project opens.
 *
 * The restore runs once per open of a project. Until it lands, nothing is
 * saved, so the fresh Dashboard strip of an open never overwrites the saved
 * one. A tab the author opens before the restore lands is kept after the
 * restored tabs, and stays active.
 *
 * A worktree switch is not an open: the strip closes on the terms of
 * TAB-FR-14 and the save records the strip that remains.
 */
import { useEffect, useRef, useState } from "react";
import type { EditSessionStore } from "../../state/editSessions";
import type { FlowSessionStore } from "../../state/flowSessions";
import {
  STRIP_UNREADABLE,
  loadRestorableStrip,
  type RestoredStrip,
} from "../../state/workspaceRestore";
import { bindWorkspaceSource, scheduleWorkspaceSave } from "../../state/workspaceSave";
import { seedRestoredScroll, serializeStrip } from "../../state/workspaceSnapshot";
import type { Tab } from "../../types";
import { logWarn } from "../../logging";
import { DASHBOARD_TAB, neverEmpty } from "./tabRecords";

export interface WorkspacePersistenceDeps {
  screen: "picker" | "ide";
  projectPath: string;
  tabs: Tab[];
  activeTab: string;
  pinnedTabs: ReadonlySet<string>;
  setTabs: (tabs: Tab[]) => void;
  setActiveTab: (id: string) => void;
  setPinnedTabs: (pinned: ReadonlySet<string>) => void;
  sessions: Pick<EditSessionStore, "openTab">;
  flows: Pick<FlowSessionStore, "openTab">;
}

/**
 * Open the editing session a restored tab is a view onto, as `openArtifact`
 * and `openDiff` do (EDT-FR-28, FLO-FR-28).
 */
function openSessionOf(tab: Tab, deps: WorkspacePersistenceDeps): void {
  if (tab.kind === "flow" && tab.artifactId) deps.flows.openTab(tab.artifactId);
  else if (tab.kind === "diff" && tab.diff) deps.sessions.openTab(tab.diff.path);
  else if ((tab.kind === "editor" || tab.kind === undefined) && tab.artifactId)
    deps.sessions.openTab(tab.artifactId);
}

/** Put the restored strip in place, after any tab the author opened meanwhile. */
function applyRestore(
  restored: RestoredStrip,
  live: { tabs: Tab[]; activeTab: string; pinnedTabs: ReadonlySet<string> },
  deps: WorkspacePersistenceDeps,
): void {
  const ids = new Set(restored.tabs.map(({ tab }) => tab.id));
  const open = new Set(live.tabs.map((t) => t.id));
  const extras = live.tabs.filter((t) => t.id !== DASHBOARD_TAB.id && !ids.has(t.id));
  // A tab the author opened meanwhile already holds its session.
  for (const { tab } of restored.tabs) if (!open.has(tab.id)) openSessionOf(tab, deps);
  seedRestoredScroll(restored.tabs.filter(({ tab }) => !open.has(tab.id)));
  deps.setTabs(neverEmpty([...restored.tabs.map(({ tab }) => tab), ...extras]));
  deps.setPinnedTabs(
    new Set([
      ...restored.tabs.filter((p) => p.pinned).map(({ tab }) => tab.id),
      ...live.pinnedTabs,
    ]),
  );
  // The author's own choice of tab, made before the restore landed, wins.
  const chose = live.activeTab !== DASHBOARD_TAB.id && open.has(live.activeTab);
  // TAB-FR-BYTE: the raw setter, so the restore is not an activation for
  // SNV-FR-65 and the vertical panel keeps its restored surface.
  deps.setActiveTab(chose ? live.activeTab : restored.activeTab);
}

export function useWorkspacePersistence(deps: WorkspacePersistenceDeps): void {
  const { screen, projectPath, tabs, activeTab, pinnedTabs } = deps;
  const live = useRef({ tabs, activeTab, pinnedTabs });
  live.current = { tabs, activeTab, pinnedTabs };
  const depsRef = useRef(deps);
  depsRef.current = deps;
  /** The project whose restore has landed, and whose strip is saved. */
  const [readyKey, setReadyKey] = useState<string | null>(null);

  // Declared before the restore effect: on an open, the reset strip must not
  // count as a change of the project that is opening.
  useEffect(() => {
    if (screen === "ide" && readyKey !== null && readyKey === projectPath) {
      scheduleWorkspaceSave();
    }
  }, [screen, projectPath, readyKey, tabs, activeTab, pinnedTabs]);

  useEffect(() => {
    const key = screen === "ide" ? projectPath : "";
    bindWorkspaceSource(null, null);
    setReadyKey(null);
    if (!key) return;
    let cancelled = false;
    void loadRestorableStrip().then((restored) => {
      if (cancelled) return;
      if (restored === STRIP_UNREADABLE) {
        // A read that failed may be temporary. Saving now would put the fresh
        // Dashboard strip over a saved strip that is still on disk.
        logWarn(["frontend"], "tab strip is not saved this session: its read failed", {
          rule: "TAB-FR-WQPN",
        });
        return;
      }
      if (restored) applyRestore(restored, live.current, depsRef.current);
      bindWorkspaceSource(key, () =>
        serializeStrip(live.current.tabs, live.current.activeTab, live.current.pinnedTabs),
      );
      setReadyKey(key);
    });
    return () => {
      cancelled = true;
      // An unmount leaves no source behind for a later mount to save from.
      bindWorkspaceSource(null, null);
    };
  }, [screen, projectPath]);
}
