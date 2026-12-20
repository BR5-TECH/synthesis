/**
 * The shell's half of the Factory surfaces (`TAB-tabs.md` TAB-FR-RHHY,
 * `HLE-hld-editor.md`, `RMP-roadmap-proposal.md`): it wires the routes that
 * open a Factory tab, an HLD file, a run, and a plan item.
 */
import { useEffect, useRef } from "react";

import { configureFactoryShell } from "../state/factoryTabs";
import type { useShellSession } from "./useShellSession";

export function useFactoryShell(
  s: ReturnType<typeof useShellSession>,
  openRun: (runId: string) => void,
): void {
  // The shell gives new functions on each render; the routes read the latest.
  const latest = useRef({ s, openRun });
  latest.current = { s, openRun };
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
      // MGD-FR-LNQZ: the Changes panel.
      openChanges: () => latest.current.s.setPanelSurface("changes"),
    });
    return () => configureFactoryShell(null);
  }, []);
}
