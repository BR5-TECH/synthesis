/**
 * The move of a project to another computer
 * (`../../specifications/core/PMV-project-move.md`, "Contract surface").
 */
import type { SettingsLeft } from "./environments";

export type MoveBlockerKind =
  | "run"
  | "run_waits"
  | "turn"
  | "factory"
  | "machine"
  | "uncommitted"
  | "git_operation"
  | "drafts_conflict"
  | "drafts_migration"
  | "not_git"
  | "no_commit";

/** PMV-FR-TUSX, PMV-FR-CQNT. */
export interface MoveBlocker {
  kind: MoveBlockerKind;
  count?: number;
  runId?: string;
  /** The name of the run or of the work stream. */
  title?: string;
}

/** PMV-FR-AXCP. */
export interface MoveStays {
  kind: "ignored" | "stash" | "terminal" | "other_worktree" | "signing" | "lfs";
  count?: number;
  names?: string[];
}

export interface MoveCheck {
  blockers: MoveBlocker[];
  goes: { branches: number; drafts: number; streams: number; runs: number };
  stays: MoveStays[];
  /** For a project of an environment: the copy on this laptop. */
  laptopCopy?: { path: string; behind: number };
}

/** PMV-FR-CFOI. */
export interface MoveDiverged {
  kind: "branch" | "draft" | "drafts" | "record";
  name: string;
  /** The new commits of each side, for a branch. */
  source?: number;
  destination?: number;
}

export interface MoveFailure {
  code: string;
  message: string;
  diverged?: MoveDiverged[];
  blockers?: MoveBlocker[];
  /** The project id of the copy that is on the destination already. */
  copy?: string;
}

export type MoveStep = "connect" | "check" | "code" | "records" | "open";

/** PMV-FR-FQKS. */
export interface ProjectMove {
  project: string;
  to: string;
  step: MoveStep;
  done?: number;
  total?: number;
  /** The size of the records, once it is known. */
  records?: number;
  /** The connection is away. */
  waits: boolean;
  failure?: MoveFailure;
  opened?: { project: string; left: SettingsLeft[] };
}
