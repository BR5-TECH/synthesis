// Synthesis branch status (SSC-synthesis-status-chrome.md)
//
// The shapes of "get synthesis status" and of `synthesis-status-changed`, as the
// backend serializes them (`src-tauri/src/synthesis_store/status.rs`). The event
// carries the whole status with the `projectId` of its project at top level.
// Re-exported from `./index`, so `from "../types"` resolves them.

/** SBM: where the migration of the project to the `synthesis` branch stands. */
export type SynthesisMigrationPhase =
  | "none"
  | "running"
  | "blocked"
  | "done"
  | "adopted";

/** SBM: why a migration cannot run, and what the author must do. */
export interface SynthesisMigrationBlocker {
  /** A fixed code, for example `uncommitted_changes`. */
  code: string;
  /** What is wrong, in one sentence. */
  message: string;
  /** What the author must do, in one sentence. */
  action: string;
}

/** SBM-FR-PVQN: what the code branch still tracks of the moved content. */
export interface SynthesisOldCopies {
  /** The short name of the ref that tracks them, for example `origin/main`. */
  base: string;
  /** How many files it tracks. */
  count: number;
  /** The local branch that removes them, when it exists. */
  branch?: string;
}

export interface SynthesisMigrationState {
  state: SynthesisMigrationPhase;
  /** The step that runs now, in words. */
  step?: string;
  blocker?: SynthesisMigrationBlocker;
  oldCopies?: SynthesisOldCopies;
}

/** SBY: where the background commit and push of the branch stands. */
export type SynthesisSyncPhase =
  | "unavailable"
  | "local_only"
  | "synced"
  | "pending"
  | "pushing"
  | "failed";

export interface SynthesisSyncState {
  state: SynthesisSyncPhase;
  /** How many commits of the branch are not on the remote. */
  pendingCommits: number;
  /** CFR-FR-YDQW: how many things of the project have two versions. */
  conflicts?: number;
  /** CFR-FR-CNTL: how many shared values of this person a colleague replaced. */
  notices?: number;
  /** SBY-FR-KDUW: how many drafts have content that is only on this machine. */
  heldDrafts?: number;
  /** A fixed code of the last failure. */
  reason?: string;
  /** When the last commit or push was tried, as RFC 3339. */
  lastAttemptAt?: string;
}

/** The whole status of one project. */
export interface SynthesisStatus {
  migration: SynthesisMigrationState;
  sync: SynthesisSyncState;
}

/** The payload of `synthesis-status-changed`: the status and its project. */
export type SynthesisStatusChangedPayload = SynthesisStatus & {
  projectId?: string;
};
