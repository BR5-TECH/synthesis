/**
 * The HLD index of the open project, read once and shared (`HLE-hld-editor.md`
 * HLE-FR-ATND, HLE-FR-FJSB): the tab strip reads it for the `HLD` chip, and
 * each HLD Editor tab for its outline.
 *
 * The first subscriber starts the read and the subscription to
 * `"hld index changed"`; the event reads it again. A read that fails leaves the
 * last index, and an index never read lists no file, so no file is an HLD file.
 */
import { useSyncExternalStore } from "react";

import * as api from "../api";
import { onHldIndexChanged } from "../factoryEvents";
import { logDebug, logWarn } from "../logging";
import { factoryErrorCode } from "./factoryErrors";
import type { HldIndex } from "../types";

const EMPTY: HldIndex = { files: [], duplicates: [], legacyIds: false };

let index: HldIndex = EMPTY;
let loaded = false;
let started = false;
let sequence = 0;
let unlisten: (() => void) | null = null;
const listeners = new Set<() => void>();

function emit(): void {
  for (const listener of listeners) listener();
}

/** HLE-FR-FJSB: read the index again. An older answer never replaces a newer one. */
export function refreshHldIndex(): void {
  const asked = ++sequence;
  // A promise chain, so a call that throws at once is a failed read too.
  Promise.resolve()
    .then(() => api.loadHldIndex())
    .then(
      (next) => {
        if (asked !== sequence) return;
        // An answer of another shape lists no file.
        index = Array.isArray(next?.files)
          ? { files: next.files, duplicates: next.duplicates ?? [], legacyIds: next.legacyIds === true }
          : EMPTY;
        loaded = true;
        logDebug(["frontend"], "hld index read", { files: index.files.length });
        emit();
      },
      (e: unknown) => {
        if (asked !== sequence) return;
        logWarn(["frontend"], "hld index read failed", { code: factoryErrorCode(e) });
      },
    );
}

function start(): void {
  if (started) return;
  started = true;
  refreshHldIndex();
  void onHldIndexChanged(() => refreshHldIndex())
    .then((fn) => {
      if (started) unlisten = fn;
      else fn();
    })
    .catch(() => {});
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  start();
  return () => listeners.delete(listener);
}

function subscribePassive(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/**
 * HLE-FR-ATND: the HLD index, followed in React. With `active` false the hook
 * reads what is held and starts no read.
 */
export function useHldIndex(active = true): HldIndex {
  return useSyncExternalStore(active ? subscribe : subscribePassive, () => index);
}

/** Whether the index was read at least once. */
export function hldIndexLoaded(): boolean {
  return loaded;
}

/** HLE-FR-ATND: whether `load_hld_index` lists `path`. */
export function isHldPath(held: HldIndex, path: string | undefined): boolean {
  return path !== undefined && held.files.some((f) => f.path === path && !f.missing);
}

/** Forget the index and stop following the event. Tests only. */
export function resetHldIndexForTest(): void {
  unlisten?.();
  unlisten = null;
  started = false;
  loaded = false;
  index = EMPTY;
  sequence += 1;
  listeners.clear();
}
