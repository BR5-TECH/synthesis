/**
 * The visit of the author to the brief (`FFL-factory-floor.md` FFL-FR-RNUD). A
 * visit starts when the window shows the first brief of a project, and it goes
 * on until the author presses **Mark as read** or the window closes. During a
 * visit, the brief counts from one instant, also when the surface mounts again.
 *
 * The core stores the instant of each answer that the author saw. So the close
 * of the window, or a crash, needs no last call.
 */
import { getWindowProjectId } from "../api/invoke";

let visits: ReadonlyMap<string, string> = new Map();

const key = () => getWindowProjectId() ?? "";

/** The instant from which the visit counts, or undefined before the first answer. */
export const visitStart = (): string | undefined => visits.get(key());

/** Start the visit at `since`, where none goes on. Null ends it. */
export function startVisit(since: string | null): void {
  const next = new Map(visits);
  if (since === null) next.delete(key());
  else if (!next.has(key())) next.set(key(), since);
  visits = next;
}

export function resetBriefVisitForTest(): void {
  visits = new Map();
}
