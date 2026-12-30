/**
 * Where an accepted edit of an agent goes
 * (`../../specifications/core/EDN-edit-destination.md`).
 */
import type { PullRequestNote } from "./runPullRequest";

/** EDN-FR-FGPQ: a place that an accepted edit can go to. */
export type EditDestination =
  | { kind: "active" }
  | { kind: "worktree"; path: string }
  | { kind: "stream"; streamId: string }
  | { kind: "task_start"; itemId: string };

/** EDN-FR-QSCR: what the author chooses. */
export type EditDestinationChoice = EditDestination | { kind: "new_stream"; name: string };

/** EDN-FR-VAFA: one place, as the dialog lists it. */
export interface DestinationOption {
  destination: EditDestination;
  /** The task, the stream, or the folder of the worktree. */
  name: string;
  /** Null for a task with no branch yet. */
  branch: string | null;
  isTask: boolean;
  /** EDN-FR-BKER: the edit belongs to this task. */
  fits: boolean;
  /** A run works on it. */
  busy: boolean;
  isMain: boolean;
}

/** EDN-FR-VAFA. */
export interface EditDestinations {
  selected: DestinationOption | null;
  reason: "chosen" | "active_branch" | "task" | "session" | null;
  options: DestinationOption[];
}

/** EDN-FR-HICV: where an accepted edit is. */
export interface LandedAt {
  name: string;
  branch?: string | null;
  destination: EditDestination;
}

/** EDN-FR-DZOC: what `"edit push failed"` carries. */
export interface EditPushFailedPayload {
  name: string;
  branch: string;
  reason: PullRequestNote;
}

export const EDIT_DESTINATION_ERRORS = {
  required: "destination_required",
  missing: "destination_missing",
  unknown: "unknown_destination",
} as const;
