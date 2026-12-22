/**
 * GRU-FR-BWXD, GRU-FR-ROBY: which proof page the proof overlay of the window
 * shows now (`../../specifications/ui/GRU-graduation-runs.md`).
 *
 * A module store, on the terms of the Export dialog: the run region opens the
 * overlay from several layers below the shell, and the window draws it once,
 * over every surface. The shell tells the store what to close before the
 * overlay opens (SNV-FR-56).
 */
import { useSyncExternalStore } from "react";

import { logInfo } from "../logging";

/** What a surface asks the overlay to show. */
export interface ProofOverlayContent {
  runId: string;
  /** The name of the run, for the title of the overlay. */
  runName: string;
  html: string;
  /** The size of the page in bytes. */
  size: number;
  /** The control that takes the focus back when the overlay closes. */
  opener: HTMLElement | null;
}

export interface ProofOverlayRequest extends ProofOverlayContent {
  /** A new number for each opening, so each opening starts fresh. */
  id: number;
}

/** Why the overlay closed. */
export type ProofCloseReason = "close" | "escape" | "other-overlay" | "window";

let current: ProofOverlayRequest | null = null;
let nextId = 1;
let opening: (() => void) | null = null;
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

function proofOverlayRequest(): ProofOverlayRequest | null {
  return current;
}

/** The overlay of the window, or `null` while it is closed. */
export function useProofOverlayRequest(): ProofOverlayRequest | null {
  return useSyncExternalStore(subscribe, proofOverlayRequest, proofOverlayRequest);
}

/** SNV-FR-56: set what the window closes before the overlay opens. */
export function setProofOverlayOpening(next: (() => void) | null): void {
  opening = next;
}

/** GRU-FR-GEAT: show one proof page. Every other floating overlay closes. */
export function openProofOverlay(content: ProofOverlayContent): void {
  opening?.();
  current = { ...content, id: nextId++ };
  logInfo(["frontend"], "proof overlay opened", { runId: content.runId, size: content.size });
  emit();
}

/**
 * GRU-FR-WPBK: close the overlay. The focus goes back to the opener only when
 * the author closed it: another overlay takes the focus for itself.
 */
export function closeProofOverlay(reason: ProofCloseReason): void {
  if (current === null) return;
  const { opener, runId } = current;
  current = null;
  logInfo(["frontend"], "proof overlay closed", { runId, reason });
  emit();
  if (reason === "close" || reason === "escape") opener?.focus();
}

/** Test support: forget the opening and the registration. */
export function resetProofOverlayForTest(): void {
  current = null;
  opening = null;
  nextId = 1;
  emit();
}
