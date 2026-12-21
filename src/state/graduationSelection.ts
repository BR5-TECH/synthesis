/**
 * What the graduation section remembers between renders of itself
 * (`../../specifications/ui/GRH-graduation-history.md` GRH-FR-ODLT,
 * GRH-FR-QVEX).
 *
 * The section is unmounted every time the author looks at the agent output and
 * mounted again when they come back, so anything held in its own state is a
 * reading position they lose by glancing elsewhere — which is exactly what
 * GRH-FR-ODLT says must not happen. What they were reading lives here instead:
 * outside the component's lifetime, for the life of the running application.
 *
 * It is **memory and not storage**. Nothing here is written to a preference or
 * to a backend operation and nothing survives a relaunch: an unread selection
 * is worth remembering for an afternoon rather than for good, and a run's own
 * state is the backend's in any case (GRU-FR-ZVTC). One project's selection is
 * never read for another.
 *
 * This is the same footing the unsent answer draft of GEA-FR-IHIZ is held on.
 */
import type { GraduationView } from "./graduationRail";

/** GRH-FR-ODLT: the run each project was left reading. */
const runByProject = new Map<string, string>();

/**
 * GRH-FR-QVEX: the view and the text filter each project was left narrowed by.
 *
 * Held here for the same reason the selection is, and on the same footing: the
 * section is unmounted every time the author looks at the agent output, so a
 * filter kept in the component's own state would be one they lose by glancing
 * elsewhere. Keyed by project, so one project's narrowing is never read for
 * another. Written to no preference and to no backend operation, and not
 * carried across a relaunch — a project this map holds nothing for opens in
 * **In-flight** with the text filter empty.
 */
const filtersByProject = new Map<string, RailFilters>();

/** GRH-FR-QVEX: what the rail's two controls are holding. */
export interface RailFilters {
  view: GraduationView;
  text: string;
}

/**
 * GRH-FR-XBWU: the route request this section has already answered.
 *
 * A surface that names a run mints a nonce for the request, so a request that
 * has been taken can be told from one that has not. It is held out here rather
 * than in the component for the same reason everything else in this module is:
 * the section is unmounted every time the author looks at the agent output, and
 * a request answered before that must not be answered again on the way back —
 * a route taken minutes ago is not a naming event, and replaying it would take
 * the author off the row and out of the position they have since chosen.
 */
let answeredRoute: number | null = null;

/** Whether this request is one the section has answered already. */
export function routeAnswered(nonce: number | undefined): boolean {
  return nonce !== undefined && answeredRoute === nonce;
}

export function rememberRoute(nonce: number | undefined): void {
  if (nonce !== undefined) answeredRoute = nonce;
}

/** GRH-FR-ODLT: the run this project was left reading, if it is still known. */
export function recallRun(projectKey: string): string | null {
  return runByProject.get(projectKey) ?? null;
}

export function rememberRun(projectKey: string, runId: string): void {
  runByProject.set(projectKey, runId);
}

/** GRH-FR-QVEX: how this project's rail was last narrowed, if it was. */
export function recallFilters(projectKey: string): RailFilters | null {
  return filtersByProject.get(projectKey) ?? null;
}

export function rememberFilters(
  projectKey: string,
  filters: RailFilters,
): void {
  filtersByProject.set(projectKey, filters);
}

/** Test seam: the whole of what is remembered, dropped. */
export function forgetEverything(): void {
  runByProject.clear();
  filtersByProject.clear();
  answeredRoute = null;
}
