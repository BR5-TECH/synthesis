/**
 * The shapes the selector and its row share
 * (`../../../specifications/ui/WSS-work-stream-selector.md` WSS-FR-BDMU).
 *
 * An update outlives the confirmation that started it, so what the row shows
 * while one runs is held by the selector rather than by the surface that opened
 * it: the author closes and reopens the dropdown while it runs.
 */

import type { WorkStreamUpdateProgress } from "../../types";

/** WSS-FR-CRJD / WSS-FR-YCAL: a refusal rendered on the row it is about. */
export interface RowError {
  id: string;
  text: string;
}

/** WSS-FR-BDMU: an update this surface started and is showing. */
export interface RunningUpdate {
  streamName: string;
  /** The latest turn reported, or null before the first one begins. */
  progress: WorkStreamUpdateProgress | null;
}

/** What confirmation or window a row has open, if any. */
export type RowSurface =
  | { kind: "none" }
  | { kind: "update"; streamId: string }
  | { kind: "delete"; streamId: string };

/**
 * WSS-FR-JMWA: what a row says about a path set it cannot fit.
 *
 * The first few paths, then a count of the rest. The whole set is on the row's
 * `title` and in the update resolution window; a row that listed every path
 * would grow past the listing's own scrolling region and take the stream's name
 * and its action out of view with it.
 */
export function namedPaths(paths: string[], shown = 3): string {
  if (paths.length <= shown) return paths.join(", ");
  const rest = paths.length - shown;
  return `${paths.slice(0, shown).join(", ")} and ${rest} more`;
}
