/**
 * The shell's half of the Factory surfaces (`TAB-tabs.md` TAB-FR-RHHY,
 * `HLE-hld-editor.md`, `RMP-roadmap-proposal.md`): it wires the routes that
 * open a Factory tab, an HLD file, a run, and a plan item.
 */
import { useEffect, useRef } from "react";

import { configureConflictShell } from "../state/conflictRoutes";
import { configureDriftShell } from "../state/driftFiles";
import { configureFactoryShell } from "../state/factoryTabs";
import { rereadHldIndex } from "../state/hldIndex";
import { resetHldPanel } from "../state/hldPanel";
import type { PanelSurface } from "../types";
import type { useShellSession } from "./useShellSession";

export function useFactoryShell(
  s: ReturnType<typeof useShellSession>,
  openRun: (runId: string) => void,
  showPanel: (surface: PanelSurface) => void,
): void {
  // The shell gives new functions on each render; the routes read the latest.
  const latest = useRef({ s, openRun, showPanel });
  latest.current = { s, openRun, showPanel };
  // HPN-FR-QWJE, HPN-FR-HUVN: the HLD of another project or worktree is another one.
  const root = `${s.projectPath}::${s.contentRootEpoch}`;
  const shownRoot = useRef(root);
  useEffect(() => {
    if (shownRoot.current === root) return;
    shownRoot.current = root;
    resetHldPanel();
    rereadHldIndex();
  }, [root]);
  useEffect(() => {
    configureFactoryShell({
      openTab: (target, label) => latest.current.s.factoryTabs.openTab(target, label),
      relabel: (target, label) => latest.current.s.factoryTabs.relabel(target, label),
      close: (target) => latest.current.s.factoryTabs.close(target),
      openFile: (path) =>
        latest.current.s.openArtifact({ id: path, name: path.split("/").pop() ?? path }),
      openRun: (runId) => latest.current.openRun(runId),
      openRuns: () => latest.current.s.openRuns(),
      showPlanItem: (itemId) => latest.current.s.showDeliveryItem(itemId),
      // WQU-FR-HFMJ: the add flow of the Map Delivery lens, with the chosen kind.
      addPlanItem: (milestoneId, kind) => {
        latest.current.s.specMap.requestPlanAdd(milestoneId, kind);
        latest.current.s.openSpecMap();
      },
      // MGD-FR-LNQZ: the Commits panel.
      openChanges: () => latest.current.showPanel("changes"),
      // HPN-FR-VMLU: the HLD panel.
      openHldPanel: () => latest.current.showPanel("hld"),
    });
    // CFP-FR-STJB: where each thing with two versions is.
    configureConflictShell({
      showPlanItem: (itemId) => latest.current.s.showDeliveryItem(itemId),
      openTask: (id, name) => latest.current.s.openTask({ id, name }),
      openFile: (path) =>
        latest.current.s.openArtifact({ id: path, name: path.split("/").pop() ?? path }),
      openSettings: (section) => latest.current.s.openProjectSettings(section),
      showNotes: () => latest.current.showPanel("notes"),
    });
    configureDriftShell({
      saveFile: async (path) => {
        const { sessions } = latest.current.s;
        const session = sessions.get(path);
        // A file with two versions asks the author in its tab, as before each other edit.
        return !session?.dirty || session.conflict || (await sessions.flush(path)).ok;
      },
    });
    return () => {
      configureFactoryShell(null);
      configureDriftShell(null);
      configureConflictShell(null);
    };
  }, []);
}
