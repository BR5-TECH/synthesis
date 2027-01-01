/**
 * TIX-ticket-index.md: the ticket search of a project. Off at the start, as in
 * the application. `?tickets` starts with it on, and `&ticketgap` gives an index
 * that is not complete and whose last update failed.
 */
const gap = () => new URLSearchParams(window.location.search).has("ticketgap");

let enabled = new URLSearchParams(window.location.search).has("tickets");

const state = () => ({
  enabled,
  ticketCount: enabled ? 128 : 0,
  lastSuccessAt: enabled ? "2026-12-30T10:00:00Z" : null,
  complete: enabled && !gap(),
  lastError:
    enabled && gap()
      ? { code: "github_rate_limited", message: "GitHub limits the rate. The update continues when GitHub permits it." }
      : null,
  updating: false,
});

export const ticketHits = () =>
  enabled
    ? [
        {
          id: "12",
          name: "Export fails for large files with a very long title that must be cut at the end of the row",
          path: "#12 · closed · Bug",
          ordinal: 0,
          group: "ticket",
          matchKind: "content",
          snippet: "The export crashes when the document is larger than 2 GB. The log shows no error.",
        },
      ]
    : [];

export const ticketGap = () =>
  enabled && gap()
    ? { ticketIndex: { complete: false, failed: true, lastSuccessAt: "2026-12-30T10:00:00Z" } }
    : {};

export function ticketSearchInvoke(cmd: string, a: Record<string, any>, notHandled: unknown) {
  switch (cmd) {
    case "get_ticket_search_state":
      return state();
    case "set_ticket_search_enabled": {
      enabled = Boolean(a.enabled);
      (globalThis as any).__fireBusEvent?.("ticket-search-changed", null);
      return state();
    }
    case "open_indexed_ticket":
      console.info(`open ticket #${a.number}`);
      return undefined;
    default:
      return notHandled;
  }
}
