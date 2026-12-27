/**
 * What one discussion holds that is neither the discussion nor its owner
 * (`CVP-conversation-presentation.md` CVP-FR-47, CVP-FR-48).
 *
 * A module-level store keyed by the discussion id, or by the discussion target
 * key for an opening composer that has no discussion id yet. It holds only what
 * the author has not sent and where the author is looking: the unsent composer
 * text, the quotes and the pending attachments, the scroll position, the unread
 * state, the outstanding agent turns that draw as pending placeholders, and the
 * inline failures.
 *
 * It is outside every component so that a change of owner surface, a tab that
 * closes and opens again, and a move between an owner layout and a conversation
 * tab all find the same state. It is memory only: nothing here is written to any
 * file or preference, and `clearAllDiscussionSessions` discards it on a project
 * or worktree change (CVP-FR-49).
 *
 * The answers to a question set are held by `./questionAnswerDrafts`, keyed by
 * the id of the set. That store is already module-level and already outlives
 * every surface, so this module does not copy it. It only discards it together
 * with the rest.
 */
import { useRef, useSyncExternalStore } from "react";

import type { PendingAttachment } from "../components/CommentAttachments";
import { logDebug } from "../logging";
import { forgetEveryDraft } from "./questionAnswerDrafts";
import { mergeKnownTurn } from "./activeAgents";
import { clearLiveText } from "./liveText";
import { clearTurnContexts, noteTurnContext } from "./turnContexts";
import { withEndedTurn, type ActivityRow } from "./turnActivity";
import type { AgentTurn, CommentQuote } from "../types";
import { followerOf, withTurnRestored } from "./turnOrder";
import { onResync } from "./resync";

export interface DiscussionSession {
  /** The unsent text of the composer. */
  body: string;
  quotes: readonly CommentQuote[];
  attachments: readonly PendingAttachment[];
  /** The scroll offset of the message list, restored when a surface mounts. */
  scrollTop: number;
  /** The list is at its foot, so a message that arrives is followed. */
  atTail: boolean;
  /** CVP-FR-TWRL: messages that arrived while the author was reading back. */
  unreadCount: number;
  /**
   * CVP-FR-CUKV: how many times the author posted in this session. A mounted
   * list goes to its foot each time the number grows.
   */
  footRequest: number;
  /** The first of them, which the unread divider is drawn above. */
  firstUnreadId: string | null;
  /**
   * Every message id a surface of this discussion has rendered. A surface that
   * mounts later compares against it, so a message that arrived while no surface
   * was mounted still counts as unread. `null` until a surface has rendered once.
   */
  seenIds: readonly string[] | null;
  /** CTA-FR-ZOLW: the outstanding turns. Running ones draw as placeholders. */
  turns: readonly AgentTurn[];
  /** The list of turns was read from the backend once in this session. */
  turnsLoaded: boolean;
  /**
   * CTA-FR-ZBIB, CTA-FR-MNPS: the tool lists of the turns that ended since a
   * turn last started in this discussion, drawn at its foot.
   */
  activityRows: readonly ActivityRow[];
  /** CMT-FR-34: the typed error of the last refused operation. */
  error: string | undefined;
  /** CTA-FR-QTNB: the typed failure of the last turn that failed. */
  turnFailure: string | undefined;
  /** CVP-FR-42: focus last stood in the composer, so a reveal returns it there. */
  focusWasComposer: boolean;
  /**
   * CVP-FR-37: a failed contribution awaits Retry. Set by the runtime of a
   * mounted surface, and read by the Comments panel row (CMP-FR-28).
   */
  failedResponse: boolean;
}

const EMPTY: DiscussionSession = Object.freeze({
  body: "",
  quotes: Object.freeze([]) as readonly CommentQuote[],
  attachments: Object.freeze([]) as readonly PendingAttachment[],
  scrollTop: 0,
  atTail: true,
  unreadCount: 0,
  footRequest: 0,
  firstUnreadId: null,
  seenIds: null,
  turns: Object.freeze([]) as readonly AgentTurn[],
  turnsLoaded: false,
  activityRows: Object.freeze([]) as readonly ActivityRow[],
  error: undefined,
  turnFailure: undefined,
  focusWasComposer: false,
  failedResponse: false,
});

let sessions: ReadonlyMap<string, DiscussionSession> = new Map();
const listeners = new Set<() => void>();

function emit(): void {
  listeners.forEach((l) => l());
}

/** Subscribe to every change of every session, for `useSyncExternalStore`. */
export function subscribeDiscussionSessions(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** One discussion's session, defaulted until something has been set on it. */
export function getDiscussionSession(key: string): DiscussionSession {
  return sessions.get(key) ?? EMPTY;
}

/**
 * Fold a change into one session. A change that alters nothing does not notify,
 * because a scroll event that moved nothing would otherwise re-render every
 * subscriber.
 */
export function patchDiscussionSession(
  key: string,
  change: Partial<DiscussionSession>,
): void {
  if (key === "") return;
  const held = getDiscussionSession(key);
  const next = { ...held, ...change };
  const same = (Object.keys(next) as (keyof DiscussionSession)[]).every(
    (field) => next[field] === held[field],
  );
  if (same) return;
  const map = new Map(sessions);
  map.set(key, next);
  sessions = map;
  emit();
}

export function setComposerBody(key: string, body: string): void {
  patchDiscussionSession(key, { body });
}

export function setComposerQuotes(key: string, quotes: readonly CommentQuote[]): void {
  patchDiscussionSession(key, { quotes: [...quotes] });
}

export function setComposerAttachments(
  key: string,
  attachments: readonly PendingAttachment[],
): void {
  patchDiscussionSession(key, { attachments: [...attachments] });
}

/** Discard what the composer holds, as a post that landed does. */
export function clearComposer(key: string): void {
  patchDiscussionSession(key, {
    body: "",
    quotes: EMPTY.quotes,
    attachments: EMPTY.attachments,
  });
}

/**
 * A post landed. What it sent goes, and what the author added while it was in
 * flight stays (VOM-FR-WYIE).
 */
export function clearSentComposer(
  key: string,
  sent: Pick<DiscussionSession, "body" | "quotes" | "attachments">,
): void {
  const held = getDiscussionSession(key);
  patchDiscussionSession(key, {
    body: held.body.startsWith(sent.body) ? held.body.slice(sent.body.length).trimStart() : held.body,
    quotes: held.quotes.filter((q) => !sent.quotes.includes(q)),
    attachments: held.attachments.filter((a) => !sent.attachments.includes(a)),
  });
}

export function setDiscussionError(key: string, error: string | undefined): void {
  patchDiscussionSession(key, { error });
}

export function setDiscussionTurnFailure(
  key: string,
  turnFailure: string | undefined,
): void {
  patchDiscussionSession(key, { turnFailure });
}

export function setFocusWasComposer(key: string, value: boolean): void {
  patchDiscussionSession(key, { focusWasComposer: value });
}

/**
 * CVP-FR-TWRL: the list scrolled. Reaching the foot clears the unread state,
 * because the messages under the divider have then been scrolled to.
 */
export function setDiscussionScroll(
  key: string,
  scrollTop: number,
  atTail: boolean,
): void {
  if (atTail) {
    patchDiscussionSession(key, {
      scrollTop,
      atTail: true,
      unreadCount: 0,
      firstUnreadId: null,
    });
    return;
  }
  patchDiscussionSession(key, { scrollTop, atTail: false });
}

/**
 * CVP-FR-TWRL: messages arrived while the author was reading back. The first of
 * them is kept across later arrivals, so the divider marks where the author
 * stopped reading rather than where the newest message begins.
 */
export function noteDiscussionArrivals(key: string, ids: readonly string[]): void {
  if (ids.length === 0) return;
  const held = getDiscussionSession(key);
  if (held.atTail) return;
  patchDiscussionSession(key, {
    unreadCount: held.unreadCount + ids.length,
    firstUnreadId: held.firstUnreadId ?? ids[0],
  });
}

/**
 * CVP-FR-CUKV: the author posted in this discussion. The list follows again and
 * the unread state clears. A mounted list goes to its foot when it reads the new
 * request; a list that mounts later opens at its foot because it is at the tail.
 */
export function requestDiscussionFoot(key: string): void {
  if (key === "") return;
  const held = getDiscussionSession(key);
  logDebug(["frontend"], "the author posted, so the discussion follows again", {
    discussionId: key,
    unread: held.unreadCount,
    footRequest: held.footRequest + 1,
  });
  patchDiscussionSession(key, {
    atTail: true,
    unreadCount: 0,
    firstUnreadId: null,
    footRequest: held.footRequest + 1,
  });
}

/** CVP-FR-TWRL: activating the unread indicator clears the unread state. */
export function clearDiscussionUnread(key: string): void {
  patchDiscussionSession(key, { unreadCount: 0, firstUnreadId: null });
}

export function setDiscussionSeen(key: string, ids: readonly string[]): void {
  patchDiscussionSession(key, { seenIds: [...ids] });
}

/**
 * CVP-FR-HWTN: the ids of the turns that have ended or were cancelled in this
 * session. Turn ids are unique for the life of the application (AGC-FR-23), so
 * a `running` record for one of these ids is stale: a dispatch result or a read
 * that was in flight while the turn ended.
 */
let endedTurnIds: ReadonlySet<string> = new Set();
/**
 * CTA-FR-ESAQ: the turns whose terminal record arrived. Apart from
 * `endedTurnIds`, which also holds a turn the author asked to stop, so a stop
 * that fails can tell a turn that runs on from one that ended meanwhile.
 */
let terminalTurnIds: ReadonlySet<string> = new Set();

/** CTA-FR-ESAQ: note a turn record that says the turn is over. */
export function noteTerminalTurn(turn: AgentTurn): void {
  if (turn.state === "running" || turn.state === "awaiting_reply") return;
  if (terminalTurnIds.has(turn.id)) return;
  terminalTurnIds = new Set(terminalTurnIds).add(turn.id);
}

/** CTA-FR-ESAQ: true when the terminal record of this turn arrived. */
export function hasTerminalRecord(turnId: string): boolean {
  return terminalTurnIds.has(turnId);
}

/**
 * Test-only: forget the terminal records, so a turn that ended in one test
 * does not read as ended in the next one.
 */
export function resetTerminalTurnsForTest(): void {
  terminalTurnIds = new Set();
}

/**
 * CTA-FR-GCKO: the ids of the turns this session has seen start. A running
 * record for an id not among them is a turn that starts now.
 */
let startedTurnIds: ReadonlySet<string> = new Set();

/**
 * CTA-FR-ZBIB: the ids of the turns whose terminal record was folded into the
 * activity rows, so a second terminal record adds no row. Kept apart from the
 * ended ids, because an optimistic cancel notes a turn ended before its
 * terminal record arrives.
 */
let rowedTurnIds: ReadonlySet<string> = new Set();

/**
 * CTA-FR-GCKO / CTA-FR-ZBIB: fold one turn record into the activity rows of its
 * discussion. A turn that starts removes every row. A turn that ends adds its
 * own row, once.
 */
function foldActivity(key: string, turn: AgentTurn): Partial<DiscussionSession> {
  const held = getDiscussionSession(key).activityRows;
  if (turn.state === "running") {
    if (startedTurnIds.has(turn.id)) return {};
    startedTurnIds = new Set(startedTurnIds).add(turn.id);
    return held.length === 0 ? {} : { activityRows: [] };
  }
  if (rowedTurnIds.has(turn.id)) return {};
  rowedTurnIds = new Set(rowedTurnIds).add(turn.id);
  const next = withEndedTurn(held, turn);
  return next === held ? {} : { activityRows: next };
}

function noteTurnEnded(turnId: string): void {
  if (endedTurnIds.has(turnId)) return;
  endedTurnIds = new Set(endedTurnIds).add(turnId);
}

/** CVP-FR-HWTN: true when this turn has ended, so it never draws as pending again. */
export function hasTurnEnded(turnId: string): boolean {
  return endedTurnIds.has(turnId);
}

/** CVP-FR-HWTN: a running record for a turn that has already ended. */
function isStale(turn: AgentTurn): boolean {
  return turn.state === "running" && endedTurnIds.has(turn.id);
}

function logStale(key: string, turn: AgentTurn, source: string): void {
  logDebug(["frontend"], "a stale running turn record was ignored", {
    discussionId: key,
    turnId: turn.id,
    source,
  });
}

/**
 * CTA-FR-ZOLW: replace the outstanding turns of one discussion. `loaded` is
 * false where a read failed, so that a later mount tries again.
 */
export function setDiscussionTurns(
  key: string,
  turns: readonly AgentTurn[],
  loaded = true,
): void {
  // CVP-FR-HWTN: a read that was in flight while a turn ended reports it running.
  const live = turns.filter((t) => !isStale(t));
  // CTA-FR-GCKO: a turn that a read finds running has already started, so it
  // removes no activity row.
  for (const t of live) startedTurnIds = new Set(startedTurnIds).add(t.id);
  patchDiscussionSession(key, { turns: live, turnsLoaded: loaded });
}

/**
 * RNC-FR-SYNC: a turn can start or end while a remote connection is lost, so each
 * discussion reads its turns again when a surface shows it.
 */
onResync(() => {
  for (const key of [...sessions.keys()]) {
    patchDiscussionSession(key, { turns: [], turnsLoaded: false });
  }
});

/**
 * CTA-FR-QXIG: fold one turn's record into the turns the discussion holds. The
 * turn keeps the position it already has, so two pending placeholders do not
 * swap when either agent begins a tool call.
 */
export function mergeDiscussionTurn(key: string, turn: AgentTurn): void {
  noteTerminalTurn(turn);
  if (turn.state !== "running") noteTurnEnded(turn.id);
  else if (isStale(turn)) {
    logStale(key, turn, "event");
    return;
  }
  patchDiscussionSession(key, {
    turns: mergeKnownTurn(getDiscussionSession(key).turns, turn),
    // CTA-FR-ZBIB / CTA-FR-GCKO.
    ...foldActivity(key, turn),
  });
}

/**
 * CVP-FR-HWTN: fold a turn event into the store whether or not a surface for
 * its discussion is mounted. The shell calls it for every event.
 */
export function followAgentTurn(turn: AgentTurn): void {
  if (turn.state !== "running") noteTurnEnded(turn.id);
  // DDS-FR-KXWQ: the figures outlive the turn's place in this store.
  noteTurnContext(turn);
  const key = turn.origin.discussionId;
  // Nothing to fold into a discussion this session never held.
  if (!key || !sessions.has(key)) return;
  mergeDiscussionTurn(key, turn);
}

/**
 * CTA-FR-ZOLW: an upsert for a turn the dispatch call just returned. CVP-FR-HWTN:
 * the call and the turn's events arrive in no fixed order, so a turn that has
 * already ended is not added again.
 */
export function upsertDiscussionTurn(key: string, turn: AgentTurn): void {
  if (isStale(turn)) {
    logStale(key, turn, "dispatch");
    return;
  }
  const held = getDiscussionSession(key).turns;
  patchDiscussionSession(key, {
    turns: [...held.filter((t) => t.id !== turn.id), turn],
    // CTA-FR-GCKO: a dispatch that started a turn removes the activity rows. A
    // dispatch that steered a running turn returns a turn already started.
    ...foldActivity(key, turn),
  });
}

/**
 * Optimistic cancel. CVP-FR-HWTN: the turn never draws as pending again.
 * Returns the id of the turn that followed it, for CTA-FR-ESAQ.
 */
export function removeDiscussionTurn(key: string, turnId: string): string | null {
  noteTurnEnded(turnId);
  const held = getDiscussionSession(key).turns;
  if (!held.some((t) => t.id === turnId)) return null;
  const follower = followerOf(held, turnId);
  patchDiscussionSession(key, { turns: held.filter((t) => t.id !== turnId) });
  return follower;
}

/**
 * CTA-FR-ESAQ: a stop of `turn` failed, so the turn runs on. It is held again
 * as running, and it is no longer counted as ended. A turn whose record
 * arrived meanwhile is newer, so it stays and nothing changes.
 */
export function restoreDiscussionTurn(
  key: string,
  turn: AgentTurn,
  follower: string | null = null,
): void {
  if (key === "" || hasTerminalRecord(turn.id)) return;
  const held = getDiscussionSession(key).turns;
  if (held.some((t) => t.id === turn.id)) return;
  if (endedTurnIds.has(turn.id)) {
    const next = new Set(endedTurnIds);
    next.delete(turn.id);
    endedTurnIds = next;
  }
  patchDiscussionSession(key, { turns: withTurnRestored(held, turn, follower) });
}

/** CTA-FR-ZOLW: the turns still running, which draw as pending placeholders. */
export function pendingTurnsOf(turns: readonly AgentTurn[]): AgentTurn[] {
  return turns.filter((t) => t.state === "running");
}

/** CVP-FR-60: drop one session, as closing an opening composer does. */
export function clearDiscussionSession(key: string): void {
  if (!sessions.has(key)) return;
  const map = new Map(sessions);
  map.delete(key);
  sessions = map;
  emit();
}

/**
 * CVP-FR-49: discard every session, together with the question answers.
 *
 * Called on a project or worktree change. It changes nothing about any
 * discussion (CVP-FR-50).
 */
export function clearAllDiscussionSessions(): void {
  forgetEveryDraft();
  clearTurnContexts();
  clearLiveText();
  endedTurnIds = new Set();
  terminalTurnIds = new Set();
  startedTurnIds = new Set();
  rowedTurnIds = new Set();
  if (sessions.size === 0) return;
  sessions = new Map();
  emit();
}

/** One discussion's session, in React. */
export function useDiscussionSession(key: string): DiscussionSession {
  return useSyncExternalStore(
    subscribeDiscussionSessions,
    () => getDiscussionSession(key),
    () => getDiscussionSession(key),
  );
}

/**
 * Some fields of one discussion's session, in React. The component renders again when
 * one of them changes, and not for each key press in the composer or each move of the
 * list, which change other fields.
 */
export function useDiscussionSessionPart<K extends keyof DiscussionSession>(
  key: string,
  ...fields: K[]
): Pick<DiscussionSession, K> {
  const held = useRef<Pick<DiscussionSession, K> | null>(null);
  const read = () => {
    const session = getDiscussionSession(key);
    const before = held.current;
    if (before && fields.every((field) => before[field] === session[field])) return before;
    held.current = Object.fromEntries(fields.map((field) => [field, session[field]])) as Pick<DiscussionSession, K>;
    return held.current;
  };
  return useSyncExternalStore(subscribeDiscussionSessions, read, read);
}
