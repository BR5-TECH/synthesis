/**
 * What another surface asks of the Dashboard conversation, and what the search
 * overlay found in it.
 *
 * A **request** goes to one comment (`DSH-dashboard.md` DSH-FR-IIZX) or posts
 * a text as a message of the author (DSH-FR-EWBC). The shell opens the
 * Dashboard for each new request, and the Dashboard takes the request when it
 * mounts or, where it is open, at once. Each request is taken one time. A newer
 * request replaces one that nobody took.
 *
 * The **conversation search** is the open overlay's query with the comments
 * that match it. The timeline dims its other marks with it
 * (`TLN-dashboard-timeline.md` TLN-FR-QTYX).
 */
import { useSyncExternalStore } from "react";

import { logDebug } from "../logging";
import type { SideThing } from "./dashboardView";

export type DashboardRequest =
  | { kind: "comment"; commentId: string }
  /** GPR-FR-EQEN: show what waits for the author, or focus the composer. */
  | { kind: "waits" }
  | { kind: "composer" }
  /** CFP-FR-OJZC: show the conflicts in the side. */
  | { kind: "conflicts"; compose?: boolean }
  | { kind: "ask"; text: string }
  /** DPR-FR-JXFI: a card outside the Dashboard opens a thing that only its side shows. */
  | { kind: "thing"; thing: SideThing };

let request: DashboardRequest | null = null;
const requestListeners = new Set<() => void>();

function publish(next: DashboardRequest): void {
  request = next;
  // The kind alone: the text of an ask is content of the author.
  logDebug(["frontend"], "a surface asks the Dashboard conversation", { kind: next.kind });
  for (const listener of [...requestListeners]) listener();
}

/** DSH-FR-IIZX: open the Dashboard at one comment of its conversation. */
export function requestDashboardComment(commentId: string): void {
  publish({ kind: "comment", commentId });
}

/** DSH-FR-EWBC: post `text` on the Dashboard. A blank text asks nothing. */
export function requestDashboardAsk(text: string): void {
  const trimmed = text.trim();
  if (trimmed !== "") publish({ kind: "ask", text: trimmed });
}

/** GPR-FR-EQEN: the control of the agent was activated on the Dashboard. */
export function requestDashboardAttention(waiting: boolean): void {
  publish({ kind: waiting ? "waits" : "composer" });
}

/** CFP-FR-OJZC, CFP-FR-YMCK: a surface outside the Dashboard asks for the conflicts, and for
 * the composer where the author discusses one. */
export function requestDashboardConflicts(compose = false): void {
  publish(compose ? { kind: "conflicts", compose } : { kind: "conflicts" });
}

/** DPR-FR-JXFI: open the Dashboard with `thing` in its side. */
export function requestDashboardThing(thing: SideThing): void {
  publish({ kind: "thing", thing });
}

/** The request that waits, taken. Null where there is none. */
export function takeDashboardRequest(): DashboardRequest | null {
  const held = request;
  request = null;
  return held;
}

/** Called after each new request. The Dashboard then takes it. */
export function subscribeDashboardRequests(listener: () => void): () => void {
  requestListeners.add(listener);
  return () => {
    requestListeners.delete(listener);
  };
}

/** TLN-FR-QTYX: the search overlay as the timeline reads it. */
export interface ConversationSearch {
  open: boolean;
  query: string;
  commentIds: ReadonlySet<string>;
  /** The instants of the found messages, for a message that has no mark. */
  times: readonly string[];
}

const CLOSED: ConversationSearch = Object.freeze({
  open: false,
  query: "",
  commentIds: new Set<string>(),
  times: [],
});

let search: ConversationSearch = CLOSED;
const searchListeners = new Set<() => void>();

function sameSearch(a: ConversationSearch, b: ConversationSearch): boolean {
  return (
    a.open === b.open &&
    a.query === b.query &&
    a.commentIds.size === b.commentIds.size &&
    [...a.commentIds].every((id) => b.commentIds.has(id))
  );
}

/** The overlay says what it shows. Null when it closes. */
export function publishConversationSearch(
  next: { query: string; commentIds: Iterable<string>; times?: readonly string[] } | null,
): void {
  const value: ConversationSearch = next
    ? { open: true, query: next.query, commentIds: new Set(next.commentIds), times: next.times ?? [] }
    : CLOSED;
  if (sameSearch(search, value)) return;
  search = value;
  for (const listener of [...searchListeners]) listener();
}

export function readConversationSearch(): ConversationSearch {
  return search;
}

export function useConversationSearch(): ConversationSearch {
  return useSyncExternalStore(
    (listener) => {
      searchListeners.add(listener);
      return () => {
        searchListeners.delete(listener);
      };
    },
    readConversationSearch,
    readConversationSearch,
  );
}

/** Forget the request and the search. The listeners stay. Tests only. */
export function resetDashboardRequestsForTest(): void {
  request = null;
  search = CLOSED;
}
