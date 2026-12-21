/**
 * The width of the outline of a feature tab (`RMP-roadmap-proposal.md`
 * RMP-FR-OZFI). One width for each feature tab of the session, so a tab that
 * opens takes the width the author set in another.
 */
import { useSyncExternalStore } from "react";

/** The narrowest outline, in pixels. Its entries stay readable at this width. */
export const OUTLINE_MIN = 160;
/** The widest outline, in pixels. */
export const OUTLINE_MAX = 480;
/** The width before the author moves the separator. */
export const OUTLINE_DEFAULT = 220;

let width = OUTLINE_DEFAULT;
const listeners = new Set<() => void>();

export function clampOutline(value: number): number {
  if (!Number.isFinite(value)) return OUTLINE_DEFAULT;
  return Math.round(Math.min(OUTLINE_MAX, Math.max(OUTLINE_MIN, value)));
}

export function featureOutlineWidth(): number {
  return width;
}

export function setFeatureOutlineWidth(next: number): void {
  const clamped = clampOutline(next);
  if (clamped === width) return;
  width = clamped;
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useFeatureOutlineWidth(): number {
  return useSyncExternalStore(subscribe, featureOutlineWidth);
}

/** Tests only. */
export function resetFeatureOutlineForTest(): void {
  width = OUTLINE_DEFAULT;
  listeners.clear();
}
