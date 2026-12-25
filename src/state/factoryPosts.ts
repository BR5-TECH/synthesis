/**
 * The requests of the author that a Factory discussion column posts when it
 * shows (`HLE-hld-editor.md` HLE-FR-TVLF, `FFL-factory-floor.md` FFL-FR-VDUV).
 *
 * **Plan this** and **Update the plan…** stand on surfaces that hold no
 * discussion. They leave the request here and open the surface that answers it.
 * The column of that surface takes the request one time and posts it on its own
 * terms, so a refusal shows where the author looks for the answer.
 */
import { useSyncExternalStore } from "react";

import { getWindowProjectId } from "../api/invoke";
import type { FactoryDiscussionTarget } from "../types";
import { factoryKindColumn, setColumnHidden } from "./discussionColumn";

const keyOf = (target: FactoryDiscussionTarget) =>
  `${getWindowProjectId() ?? ""}|${target.surface}:${target.subject ?? ""}`;

let posts: ReadonlyMap<string, string> = new Map();
let version = 0;
const listeners = new Set<() => void>();

function emit(): void {
  version += 1;
  listeners.forEach((l) => l());
}

/** Leave a request for the column of `target`, and make sure that the column shows. */
export function requestFactoryPost(target: FactoryDiscussionTarget, text: string): void {
  posts = new Map(posts).set(keyOf(target), text);
  setColumnHidden(factoryKindColumn(target.surface), false);
  emit();
}

/** The request of a column, taken. Null when there is none. */
export function takeFactoryPost(target: FactoryDiscussionTarget): string | null {
  const text = posts.get(keyOf(target)) ?? null;
  if (text === null) return null;
  const next = new Map(posts);
  next.delete(keyOf(target));
  posts = next;
  return text;
}

/**
 * Leave a request, and open the surface that answers it. Where the surface does
 * not open, the request goes too: a later visit must not post an old request.
 */
export async function postAndOpen(
  target: FactoryDiscussionTarget,
  text: string,
  open: () => Promise<boolean>,
): Promise<boolean> {
  requestFactoryPost(target, text);
  const opened = await open();
  if (!opened) takeFactoryPost(target);
  return opened;
}

/** Changes each time a request arrives. */
export function useFactoryPostVersion(): number {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => version,
    () => version,
  );
}

export function resetFactoryPostsForTest(): void {
  posts = new Map();
  emit();
}
