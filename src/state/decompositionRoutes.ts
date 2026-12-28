/**
 * The routes of the decomposition surfaces to the shell
 * (`DCR-task-change-review.md` DCR-FR-HWLA, DCR-FR-RJZP, DCR-FR-QQLE;
 * `CMT-comments.md` CMT-FR-MPKL).
 *
 * Registered by the shell rather than threaded as props, on the terms
 * `promptProposals.ts` registers its route: the cards sit several layers below
 * the tab strip that knows how to open a tab.
 */
import { useSyncExternalStore } from "react";

import { logInfo } from "../logging";
import type { TaskSummary } from "../types";

export interface DecompositionRoutes {
  openTask: (taskId: string) => void;
  /** The Tasks panel's row of a task, for its status and its marker. */
  taskOf: (taskId: string) => TaskSummary | undefined;
  openPreview: (proposalId: string, label: string) => void;
  closePreview: (proposalId: string) => void;
}

let routes: DecompositionRoutes | null = null;

/** Wire the routes to the running shell. Called once, as the shell mounts. */
export function configureDecompositionRoutes(next: DecompositionRoutes | null): void {
  routes = next;
}

/** The row the shell holds for a task, if any. */
export function taskSummaryOf(taskId: string): TaskSummary | undefined {
  return routes?.taskOf(taskId);
}

/** CRA-FR-HVEH: open the New Artifact tab of one task. */
export function openTaskTab(taskId: string): void {
  routes?.openTask(taskId);
}

/** DCR-FR-HWLA: open the task preview tab of one proposal. */
export function openTaskPreview(proposalId: string, label: string): void {
  routes?.openPreview(proposalId, label);
}

/** DCR-FR-RJZP / TAB-FR-OMWY: close it when its proposal is decided or withdrawn. */
export function closeTaskPreview(proposalId: string): void {
  routes?.closePreview(proposalId);
}

/** The card the author asked to be shown, which the card scrolls to and clears. */
let revealing: string | null = null;
const listeners = new Set<() => void>();

/** CMT-FR-MPKL / DCR-FR-QQLE: open the original task's tab and show the card. */
export function showNewTaskCard(taskId: string, proposalId: string): void {
  routes?.openTask(taskId);
  revealing = proposalId;
  logInfo(["frontend"], "a new-task proposal was asked to be shown", { taskId, proposalId });
  for (const listener of listeners) listener();
}

/** The card to reveal now, if any. */
export function useRevealedCard(): string | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => revealing,
  );
}

/** The card has been shown; nothing more to reveal. */
export function clearRevealedCard(proposalId: string): void {
  if (revealing !== proposalId) return;
  revealing = null;
  for (const listener of listeners) listener();
}

/** DCR-FR-AMLR: the Discuss route of each open task tab, by task. */
const discussRoutes = new Map<string, (proposalId: string) => void>();

/** A New Artifact tab registers its Discuss route while it is mounted. */
export function registerDiscussRoute(
  taskId: string,
  route: (proposalId: string) => void,
): () => void {
  discussRoutes.set(taskId, route);
  return () => {
    if (discussRoutes.get(taskId) === route) discussRoutes.delete(taskId);
  };
}

/** DCR-FR-AMLR: Discuss on one proposed task, in its task's tab. */
export function discussNewTask(taskId: string, proposalId: string): void {
  discussRoutes.get(taskId)?.(proposalId);
}
