/**
 * Which files show in the page view of their Editor tab (`PGV-page-view.md`
 * PGV-FR-WQTB).
 *
 * A module store, because the choice belongs to a file and outlives its tab.
 * It is stored per project in the layout record (`SNV-shell-navigation.md`
 * SNV-FR-08), keyed by the project-relative path.
 */
import { useSyncExternalStore } from "react";

import { logDebug, logWarn } from "../logging";
import { loadLayoutPreferences, patchLayoutPreferences } from "./layoutPreferences";

let choices: ReadonlyMap<string, boolean> = new Map();
/** The project whose record holds the choices. `null` stores nothing. */
let projectKey: string | null = null;
const listeners = new Set<() => void>();

function emit(): void {
  for (const listener of [...listeners]) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Whether the file at `path` shows in the page view. Off until it is chosen. */
export function pageViewChosen(path: string): boolean {
  return choices.get(path) ?? false;
}

export function usePageViewChosen(path: string): boolean {
  return useSyncExternalStore(subscribe, () => pageViewChosen(path));
}

/** PGV-FR-WQTB: keep the choice for the file, and store it. */
export function choosePageView(path: string, on: boolean): void {
  if (pageViewChosen(path) === on) return;
  choices = new Map(choices).set(path, on);
  logDebug(["frontend"], "the page view of a file was switched", { path, on });
  emit();
  if (!projectKey) return;
  // The entry joins the record as it is at that moment, so the choice of
  // another file stays.
  void patchLayoutPreferences(projectKey, (base) => ({
    filePageView: { ...(base.filePageView ?? {}), [path]: on },
  })).catch((error: unknown) => {
    logWarn(["frontend"], "the page view of a file was not stored", {
      path,
      error: error instanceof Error ? error.name : typeof error,
    });
  });
}

/** PGV-FR-WQTB: restore the choices of the project that opens. */
export async function restorePageViews(key: string): Promise<void> {
  if (projectKey !== key) {
    projectKey = key;
    // A path of one project says nothing about the same path of another.
    if (choices.size > 0) {
      choices = new Map();
      emit();
    }
  }
  if (!key) return;
  const prefs = await loadLayoutPreferences(key);
  if (projectKey !== key) return;
  const next = new Map(choices);
  for (const [path, on] of Object.entries(prefs.filePageView ?? {})) {
    // A choice made while the record was read is newer than the record.
    if (typeof on === "boolean" && !choices.has(path)) next.set(path, on);
  }
  if (next.size === choices.size) return;
  choices = next;
  emit();
}

/** Forget everything. Tests only. */
export function resetPageViewsForTest(): void {
  choices = new Map();
  projectKey = null;
  listeners.clear();
}
