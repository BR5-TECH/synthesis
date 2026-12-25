/**
 * The return of a lost connection (`../../specifications/core/RNC-remote-connection.md`
 * RNC-FR-SYNC, `../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-BACK).
 *
 * While the link was down the window heard no event. So what follows an event
 * reads its state again. A surface of the shell is mounted again by the epoch,
 * and a store that outlives the surfaces registers a read here.
 */
import { useSyncExternalStore } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";

import { onProjectContinued, onProjectResynced } from "../environmentEvents";
import { logInfo, logWarn } from "../logging";

let epoch = 0;
/** The returns that missed no event (RNU-FR-CNTN). */
let continued = 0;
let following: Promise<UnlistenFn> | null = null;
const readers = new Set<() => void>();
const joiners = new Set<() => void>();
const listeners = new Set<() => void>();

/** Read everything again now, as after a reconnection. */
export function resyncNow(): void {
  epoch += 1;
  logInfo(["frontend"], "the window reads its state again after a reconnection", {
    readers: readers.size,
  });
  // A reader can add or remove one.
  for (const read of [...readers]) read();
  for (const listener of [...listeners]) listener();
}

/** RNU-FR-CNTN: only what a connection carried itself joins it again. */
function continueNow(): void {
  continued += 1;
  logInfo(["frontend"], "the window goes on after a reconnection", { joiners: joiners.size });
  for (const join of [...joiners]) join();
  for (const listener of [...listeners]) listener();
}

function follow(): void {
  if (following) return;
  following = Promise.all([onProjectResynced(resyncNow), onProjectContinued(continueNow)]).then(
    (stops) => () => stops.forEach((stop) => stop()),
  );
  following.catch((error: unknown) => {
    following = null;
    logWarn(["frontend"], "reconnections cannot be followed", { error: String(error) });
  });
}

function unfollow(): void {
  void following?.then((stop) => stop()).catch(() => {});
  following = null;
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  follow();
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) unfollow();
  };
}

/**
 * Read something again after each reconnection. The answer ends it. The shell
 * follows the event for all of them (`useResyncEpoch`).
 */
export function onResync(read: () => void): () => void {
  readers.add(read);
  return () => readers.delete(read);
}

/**
 * Join something to the connection again after a return that missed no event. The
 * answer ends it.
 */
export function onContinue(join: () => void): () => void {
  joiners.add(join);
  return () => joiners.delete(join);
}

/**
 * What a store holds after it read a list again. An entry that an event brought
 * while the read was on its way is newer than the read. Each other one is as the
 * read says, or it is gone.
 */
export function foldReading<T extends { id: string }>(
  before: readonly T[],
  now: readonly T[],
  read: readonly T[],
): T[] {
  const newer = now.filter((entry) => !before.includes(entry));
  return [...newer, ...read.filter((entry) => !newer.some((one) => one.id === entry.id))];
}

/**
 * For an event that says only "read it again": the handler also runs after each
 * reconnection. The answer ends both.
 */
export function alsoAfterResync(
  following: Promise<UnlistenFn>,
  handler: () => void,
): Promise<UnlistenFn> {
  return following.then((stop) => {
    const stopReading = onResync(handler);
    return () => {
      stop();
      stopReading();
    };
  });
}

/** Counts the reconnections of this window. */
export function useResyncEpoch(): number {
  return useSyncExternalStore(subscribe, () => epoch);
}

/** Counts each return of the connection, also one that missed no event. */
export function useReturnEpoch(): number {
  return useSyncExternalStore(subscribe, () => epoch + continued);
}

export function resetResyncForTest(): void {
  epoch = 0;
  continued = 0;
  unfollow();
  readers.clear();
  joiners.clear();
  listeners.clear();
}
