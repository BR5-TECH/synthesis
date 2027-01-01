/** The words of the state of the ticket index, for search and for settings. */
import type { TicketIndexGap } from "../types";

/** The time of the last successful update, or `never`. */
export function updateTime(at: string | null): string {
  return at ? new Date(at).toLocaleString() : "never";
}

/** SCH-FR-LJOM: why an empty Tickets group does not prove that no ticket exists. */
export function ticketGapLine(gap: TicketIndexGap): string {
  const cause = gap.complete
    ? "The last update of the ticket index failed."
    : gap.failed
      ? "The ticket index is not complete, and its last update failed."
      : "The ticket index is not complete.";
  return `${cause} Last successful update: ${updateTime(gap.lastSuccessAt)}.`;
}
