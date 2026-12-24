/**
 * The edit redirect of the open project, as the client holds it
 * (`EDR-edit-redirect.md` EDR-FR-JZVG, EDR-FR-RAFI, EDR-FR-SIZE).
 *
 * The backend keeps the choice (`ERS-edit-redirect-session.md` ERS-FR-UTOZ).
 * This store holds the last answer of `"get edit redirect"`, so the edit gate
 * reads it with no call. It follows the choice after each set and clear, and
 * it reads again on `"edit redirect changed"`. When a stream is removed, it
 * learns that from `"work streams changed"`.
 */
import * as api from "../api";
import { onEditRedirectChanged, onWorkStreamsChanged } from "../events";
import { logInfo, logWarn } from "../logging";
import type { EditRedirect, EditRedirectChoice } from "../types";
import { onResync } from "./resync";

export interface EditRedirectSnapshot {
  /** Whether `"get edit redirect"` answered at least once. */
  known: boolean;
  redirect: EditRedirect | null;
  /** The ids of the streams that the project no longer lists. */
  removed: ReadonlySet<string>;
}

let snapshot: EditRedirectSnapshot = { known: false, redirect: null, removed: new Set() };
/** The number of live subscriptions to the events. Above zero, `known` holds. */
let watching = 0;
let reading: Promise<void> | null = null;
const listeners = new Set<() => void>();

function publish(next: Partial<EditRedirectSnapshot>): void {
  snapshot = { ...snapshot, ...next };
  for (const listener of listeners) listener();
}

export function subscribeEditRedirect(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function editRedirectSnapshot(): EditRedirectSnapshot {
  return snapshot;
}

/**
 * Whether the held answer is current. Without a subscription to the events,
 * nothing keeps it current, so a reader reads again.
 */
export function isEditRedirectKnown(): boolean {
  return snapshot.known && watching > 0;
}

/** Whether the project no longer lists the stream (EDR-FR-SIZE). */
export function isStreamRemoved(streamId: string): boolean {
  return snapshot.removed.has(streamId);
}

/** `"get edit redirect"`: read the choice and hold it. Never rejects. */
export function readEditRedirect(): Promise<void> {
  if (reading) return reading;
  const mine = api
    .getEditRedirect()
    .then((redirect) => {
      publish({ known: true, redirect });
    })
    .catch((e) => {
      logWarn(["frontend"], "edit redirect read failed", { error: String(e) });
      publish({ known: true, redirect: null });
    })
    .finally(() => {
      if (reading === mine) reading = null;
    });
  reading = mine;
  return mine;
}

/**
 * `"set edit redirect (choice)"`. Holds the answer. A refusal rejects with the
 * text of the backend, and the held choice stays as it was.
 */
export async function chooseEditRedirect(choice: EditRedirectChoice): Promise<EditRedirect> {
  const redirect = await api.setEditRedirect(choice);
  publish({ known: true, redirect });
  // EDR-FR-UQDM: the kind of the choice and the stream id, no path.
  logInfo(["frontend"], "edit redirect chosen", {
    kind: choice.kind,
    streamId: redirect.kind === "stream" ? redirect.streamId : "",
  });
  return redirect;
}

/** `"clear edit redirect"`. */
export async function clearEditRedirectChoice(): Promise<void> {
  await api.clearEditRedirect();
  publish({ known: true, redirect: null });
  logInfo(["frontend"], "edit redirect cleared", {});
}

/** The ids of the streams that tabs name, so a removal is known for them too. */
let namedByTabs: readonly string[] = [];

/**
 * EDR-FR-SIZE: read the listing of the streams. A stream that a tab or the
 * redirect names and the listing does not hold is removed. A removed stream
 * that the listing holds again is not.
 */
async function refreshRemoved(): Promise<void> {
  let live: Set<string>;
  try {
    live = new Set((await api.listWorkStreams()).map((s) => s.stream.id));
  } catch (e) {
    logWarn(["frontend"], "edit redirect could not read the streams", { error: String(e) });
    return;
  }
  const redirect = snapshot.redirect;
  const named = new Set(namedByTabs);
  if (redirect?.kind === "stream") named.add(redirect.streamId);
  const removed = new Set<string>();
  for (const id of named) if (!live.has(id)) removed.add(id);
  if (redirect?.kind === "stream" && removed.has(redirect.streamId)) {
    logInfo(["frontend"], "edit redirect stream removed", { streamId: redirect.streamId });
    publish({ redirect: null, removed });
    void readEditRedirect();
    return;
  }
  publish({ removed });
}

/** The tabs name these streams: check them against the listing. */
export function noteStreamsOfTabs(streamIds: readonly string[]): void {
  if (streamIds.join("\u0000") === namedByTabs.join("\u0000")) return;
  namedByTabs = streamIds;
  if (streamIds.length > 0) void refreshRemoved();
}

/**
 * Follow the events of the redirect for the open project. The shell calls it
 * once and calls the returned function when it unmounts.
 */
export function startEditRedirectSession(): () => void {
  watching += 1;
  let stopped = false;
  const unlisten: Array<() => void> = [];
  const keep = (promise: Promise<() => void>) => {
    void promise
      .then((off) => {
        if (stopped) off();
        else unlisten.push(off);
      })
      .catch((e) => logWarn(["frontend"], "edit redirect events not followed", { error: String(e) }));
  };
  unlisten.push(
    onResync(() => {
      void readEditRedirect();
      void refreshRemoved();
    }),
  );
  keep(onEditRedirectChanged(() => void readEditRedirect()));
  keep(onWorkStreamsChanged(() => void refreshRemoved()));
  // The first read waits for the first need: the edit gate reads the choice
  // when a file of a main branch opens, so a project that never edits on a main
  // branch sends no call. A choice of another project is not kept.
  publish({ known: false, redirect: null, removed: new Set() });
  return () => {
    stopped = true;
    watching = Math.max(0, watching - 1);
    for (const off of unlisten.splice(0)) off();
  };
}

export function resetEditRedirectForTest(): void {
  snapshot = { known: false, redirect: null, removed: new Set() };
  watching = 0;
  reading = null;
  namedByTabs = [];
  focusKey = null;
  listeners.clear();
}

/** For tests: hold an answer as if `"get edit redirect"` returned it. */
export function setEditRedirectForTest(redirect: EditRedirect | null): void {
  snapshot = { ...snapshot, known: true, redirect };
  watching = Math.max(watching, 1);
}

/** EDR-FR-PUCS: the document that takes focus once it is loaded. */
let focusKey: string | null = null;

export function requestEditorFocus(key: string): void {
  focusKey = key;
}

/** True once for the document that `requestEditorFocus` named. */
export function takeEditorFocus(key: string): boolean {
  if (focusKey !== key) return false;
  focusKey = null;
  return true;
}

/** For tests: the project no longer lists this stream. */
export function setStreamRemovedForTest(streamId: string): void {
  snapshot = { ...snapshot, removed: new Set([...snapshot.removed, streamId]) };
}
