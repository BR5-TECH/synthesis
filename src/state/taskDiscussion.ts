/**
 * What the New Artifact tab's review holds that is neither the task nor the
 * conversation (`DCR-task-change-review.md`): the hunk under review and the
 * requests to show it.
 *
 * How the tab is split between its columns is the shared column store's
 * (`./discussionColumn.ts`), which the Editor tab uses too. The task-named
 * functions below reach that store under the task's own column key.
 *
 * A module-level store rather than tab state, because the hunk under review
 * must survive the tab being backgrounded and returned to.
 */
import { useSyncExternalStore } from "react";

import type { SplitRatio } from "../components/TaskDiscussion/ratio";
import {
  discussionColumnState,
  taskColumn,
  resetDiscussionColumns,
  setColumnHidden,
  setColumnRatio,
  type DiscussionColumnState,
} from "./discussionColumn";

/** What one task's review holds that the discussion itself does not. */
export interface TaskReviewState {
  /** DCR-FR-12: the hunk the review bar and the action chip are about. */
  focusedHunkId: string | null;
  /**
   * CMT-FR-48 / DDS-FR-PBXN: how many times the author asked to see a change
   * in the document. A new count scrolls the document to the focused change,
   * also when that change is already the focused one.
   */
  hunkReveal: number;
}

/** A task's column and review state together, as one read. */
export type TaskDiscussionState = DiscussionColumnState & TaskReviewState;

const INITIAL: TaskReviewState = {
  focusedHunkId: null,
  hunkReveal: 0,
};

let states: ReadonlyMap<string, TaskReviewState> = new Map();
const listeners = new Set<() => void>();

function emit(): void {
  listeners.forEach((l) => l());
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function reviewState(taskId: string): TaskReviewState {
  return states.get(taskId) ?? INITIAL;
}

/** One task's column and review state, defaulted until something is set. */
export function taskDiscussionState(taskId: string): TaskDiscussionState {
  return { ...discussionColumnState(taskColumn(taskId)), ...reviewState(taskId) };
}

function update(taskId: string, change: Partial<TaskReviewState>): void {
  const held = reviewState(taskId);
  const next = { ...held, ...change };
  if (
    next.focusedHunkId === held.focusedHunkId &&
    next.hunkReveal === held.hunkReveal
  ) {
    return;
  }
  const map = new Map(states);
  map.set(taskId, next);
  states = map;
  emit();
}

/** DDS-FR-PNXR: how this task's tab is split, restored per task. */
export function setTaskRatio(taskId: string, ratio: SplitRatio): void {
  setColumnRatio(taskColumn(taskId), ratio);
}

/** DDS-FR-XQMF: whether this task's discussion column is hidden. */
export function setTaskDiscussionHidden(taskId: string, hidden: boolean): void {
  setColumnHidden(taskColumn(taskId), hidden);
}

/**
 * DCR-FR-GNRL / PCR-FR-QHZN: the key the review state of one file's Editor tab
 * is kept under. The review state of a task is kept under its task id; the
 * prefix keeps the two apart.
 */
export function artifactReviewKey(artifactId: string): string {
  return `artifact:${artifactId}`;
}

/** DCR-FR-12: the hunk the review is on. */
export function setFocusedHunk(taskId: string, hunkId: string | null): void {
  update(taskId, { focusedHunkId: hunkId });
}

/**
 * CMT-FR-48 / DDS-FR-PBXN: put the review on this hunk and scroll the document
 * to it, also when the review is on it already.
 */
export function revealHunk(taskId: string, hunkId: string): void {
  const held = reviewState(taskId);
  update(taskId, { focusedHunkId: hunkId, hunkReveal: held.hunkReveal + 1 });
}

/** One task's review state, in React. */
export function useTaskReviewState(taskId: string): TaskReviewState {
  return useSyncExternalStore(
    subscribe,
    () => reviewState(taskId),
    () => reviewState(taskId),
  );
}

/**
 * DCR-FR-33: everything here belongs to the project it was read in, and is
 * discarded when the project closes or the active worktree changes — the
 * column splits of every task and every file with it.
 */
export function resetTaskDiscussions(): void {
  states = new Map();
  resetDiscussionColumns();
  emit();
}
