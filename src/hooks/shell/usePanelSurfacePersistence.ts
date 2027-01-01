/**
 * OVW-FR-05 / SNV-FR-RKWD: the vertical panel surface last selected in a
 * project is selected again when the project opens.
 *
 * `resetViewport` selects the Project panel first; the saved surface replaces
 * it once the layout record is read, unless the author has chosen a surface
 * meanwhile. A worktree switch selects the Project panel again (OVW-FR-12),
 * and that choice is saved like any other.
 */
import { useEffect, useRef } from "react";
import { logWarn } from "../../logging";
import { loadLayoutPreferences, patchLayoutPreferences } from "../../state/layoutPreferences";
import type { PanelSurface } from "../../types";

const SURFACES: readonly PanelSurface[] = [
  "library",
  "hld",
  "documents",
  "notes",
  "comments",
  "changes",
  "drafts",
  "terminals",
];

const isPanelSurface = (v: unknown): v is PanelSurface =>
  typeof v === "string" && (SURFACES as readonly string[]).includes(v);

export function usePanelSurfacePersistence(
  screen: "picker" | "ide",
  projectPath: string,
  panelSurface: PanelSurface,
  setPanelSurface: (surface: PanelSurface) => void,
): void {
  /** The project whose saved surface has been read. */
  const ready = useRef<string | null>(null);
  /** The author chose a surface before the saved one was read. */
  const touched = useRef(false);
  const previous = useRef(panelSurface);

  const save = (project: string, surface: PanelSurface) =>
    void patchLayoutPreferences(project, { verticalPanelSurface: surface }).catch((e) =>
      logWarn(["frontend"], "panel surface save failed", {
        error: e instanceof Error ? e.message : String(e),
        rule: "SNV-FR-RKWD",
      }),
    );

  // Declared before the restore effect, so the reset of an open is seen while
  // `ready` still names the previous project and the restore clears it.
  useEffect(() => {
    if (previous.current === panelSurface) return;
    previous.current = panelSurface;
    if (screen !== "ide" || !projectPath) return;
    if (ready.current !== projectPath) {
      touched.current = true;
      return;
    }
    save(projectPath, panelSurface);
  }, [screen, projectPath, panelSurface]);

  useEffect(() => {
    ready.current = null;
    touched.current = false;
    if (screen !== "ide" || !projectPath) return;
    let cancelled = false;
    void loadLayoutPreferences(projectPath).then((prefs) => {
      if (cancelled) return;
      const saved = prefs.verticalPanelSurface;
      if (touched.current) {
        // The author chose a surface before the saved one was read: keep it.
        save(projectPath, previous.current);
      } else if (isPanelSurface(saved)) {
        previous.current = saved;
        setPanelSurface(saved);
      }
      ready.current = projectPath;
    });
    return () => {
      cancelled = true;
    };
    // `setPanelSurface` is a state setter and never changes.
  }, [screen, projectPath]);
}
