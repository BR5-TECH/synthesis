/**
 * The ticket search of a project (`TIX-ticket-index.md`): its switch, the state
 * of its index, and the open of an indexed ticket.
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type { TicketSearchState } from "../types";

/** TIX-FR-OQNE: the switch of this project and the state of its index. */
export const getTicketSearchState = () =>
  invoke<TicketSearchState>("get_ticket_search_state");

/** TIX-FR-XPPW: turn ticket search on or off for this project. */
export const setTicketSearchEnabled = (enabled: boolean) =>
  invoke<TicketSearchState>("set_ticket_search_enabled", { enabled });

/** TIX-FR-ZYEO: open the issue page of an indexed ticket in the browser. */
export const openIndexedTicket = (number: number) =>
  invoke<void>("open_indexed_ticket", { number });
