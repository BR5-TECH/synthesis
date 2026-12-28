/**
 * The routes of the conflict panel to the shell (`CFP-conflict-panel.md`
 * CFP-FR-STJB, CFP-FR-OJZC): each place that can hold two versions of one thing, and
 * the panel itself. The shell gives them once.
 */
import type { Conflict } from "../types";
import { requestDashboardConflicts } from "./dashboardRequests";
import { askConflictFocus, openConflict } from "./conflicts";
import { settingSectionOf } from "./settingNames";

export interface ConflictShellRoutes {
  showPlanItem: (itemId: string | null) => void;
  openTask: (id: string, name: string) => void;
  openFile: (path: string) => void;
  openSettings: (section: string | null) => void;
  showNotes: () => void;
}

let routes: ConflictShellRoutes | null = null;

export function configureConflictShell(next: ConflictShellRoutes | null): void {
  routes = next;
}

/** CFP-FR-STJB: what opens the thing of a conflict, or null where nothing shows it. */
export function conflictOpener({ unit, piece }: Pick<Conflict, "unit" | "piece">): (() => void) | null {
  const to = routes;
  if (!to) return null;
  switch (unit.kind) {
    case "plan":
      return () => to.showPlanItem(piece.key[0] === "items" ? (piece.key[1] ?? null) : null);
    case "task":
      return unit.id ? () => to.openTask(unit.id as string, unit.name) : null;
    case "setting":
      return () => to.openSettings(settingSectionOf(piece.key));
    case "agent":
      return () => to.openSettings("agents");
    case "note":
      return () => to.showNotes();
    case "file_type":
      return piece.key[1] ? () => to.openFile(piece.key[1]) : null;
    default:
      return null;
  }
}

/** CFP-FR-OJZC: show the panel beside the conversation, at one conflict or at the open one. */
export function showConflicts(id: string | null = null): void {
  if (id !== null) openConflict(id);
  askConflictFocus();
  requestDashboardConflicts();
}
