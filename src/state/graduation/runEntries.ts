/**
 * The entry ids of the agent notes and the follow-ups of a run
 * (`../../../specifications/ui/INB-decision-inbox.md` INB-FR-XMNU,
 * `../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-LKDU,
 * GRU-FR-HFOJ).
 *
 * The run region marks each row with its entry id, and a route of the
 * decision inbox names the entry id that the run tab brings into view.
 */

/** The entry id of one agent note. */
export const noteEntryId = (noteId: string) => `note:${noteId}`;

/** The entry id of one follow-up. */
export const followUpEntryId = (followUpId: string) => `follow_up:${followUpId}`;

/** The row of `entry` inside `root`, or null where the root does not show it. */
export function entryElement(root: ParentNode | null, entry: string): HTMLElement | null {
  if (!root) return null;
  for (const node of root.querySelectorAll<HTMLElement>("[data-entry-id]")) {
    if (node.dataset.entryId === entry) return node;
  }
  return null;
}
