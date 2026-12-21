/**
 * Work streams, as the frontend reads them
 * (`../../specifications/core/WKS-work-streams.md`).
 *
 * A work stream is a named branch and working copy the application owns and
 * that lives longer than one run. Runs execute in it and commit onto it.
 */

import type { GraduationEscalation, RunPullRequest } from "./graduation";

/** WKS-FR-QMTV: what one stream is. */
export interface WorkStream {
  id: string;
  projectKey: string;
  /** The author's own name for the stream. */
  name: string;
  /** `synthesis-work/stream/<slug>`. */
  branch: string;
  /** Absolute, under the application's short data root. */
  worktreePath: string;
  /** The branch it was created from. It is the target of its pull requests (RPR-FR-UDHT). */
  baseBranch: string;
  baseRevision: string;
  createdAt: string;
  /** WKS-FR-JQJA: the run holding it, or null. Durable. */
  busyRunId?: string | null;
  /** WKS-FR-AXRD: Git lists it but its directory has gone. */
  isMissing: boolean;
  /** WKS-FR-IJNP: the newest pull request of the stream's runs (RPR-FR-LXUO). */
  pullRequest?: RunPullRequest | null;
}

/** WKS-FR-SGCM: one stream as a listing reports it. */
export interface WorkStreamSummary {
  stream: WorkStream;
  /** WKS-FR-YBST: read from the run order index, never from run records. */
  queuedRunCount: number;
  /** Commits the base branch does not hold. */
  aheadOfBase: number;
  /**
   * WKS-FR-RJPD: commits the recorded base branch holds and this stream does
   * not. Zero means the stream is up to date with its base, which is what
   * disables Update on the row (WSS-FR-HZVQ).
   */
  behindBase: number;
  /**
   * WKS-FR-KFVJ: the base branch's tip when this listing was read. It is the
   * revision the stream update window displays and pins on confirmation.
   */
  baseTipRevision: string;
  /** WKS-FR-UBGX: the first of the commits counted by `behindBase`. */
  missingCommits: StreamUpdateCommit[];
  /** WKS-FR-SGCM: what this stream's last update did, or nothing. */
  update?: StreamUpdateRecord | null;
  /** WKS-FR-AIWE: the branch is gone and the working copy directory is not. */
  branchMissing: boolean;
}

/**
 * GRB-FR-SRVN: one path a reconciliation could not settle, as the record keeps
 * it.
 *
 * No content and no container path: what survives is the path and what either
 * side did to it.
 */
export interface StreamMergeConflict {
  /** Project-relative. */
  path: string;
  /** `created` | `updated` | `deleted` | `unchanged`, or empty where unknown. */
  baseChange: string;
  streamChange: string;
}

/** GRB-FR-KMXT: one decision the author has already made about an update. */
export interface StreamMergeDecision {
  /** The recorded position of the question this answers. */
  position: number;
  question: string;
  answer: string;
  summary: string;
}

// --- Update (base branch → stream) ----------------------------------------
//
// The opposite direction to a merge: an update brings the stream branch up to a
// pinned revision of the branch it was created from. It is a durable operation
// of its own, with a record of its own beside the stream's merge run link.

/** WKS-FR-NRQT: which direction Git is asked to take the stream up to its base. */
export type StreamUpdateStrategy = "merge_source" | "rebase_source";

/** WKS-FR-VQRD: where one stream's last update stands. */
export type StreamUpdateState =
  | "running"
  | "updated"
  | "nothing_to_update"
  | "conflicted"
  | "escalated"
  | "cancelled"
  | "failed";

/** WKS-FR-UBGX: one commit the stream is missing from its base branch. */
export interface StreamUpdateCommit {
  /** The full object id. */
  revision: string;
  /** The commit's first line. */
  summary: string;
  author: string;
  committedAt: string;
}

/**
 * WKS-FR-ZKUP: what one stream's most recent update did.
 *
 * An update outlives the window that started it, so this — and not the call
 * that started it — is what every surface reads an update from.
 */
export interface StreamUpdateRecord {
  streamId: string;
  projectKey: string;
  state: StreamUpdateState;
  /** WKS-FR-AMWE: the strategy the author chose. */
  strategy: StreamUpdateStrategy;
  /** The attempt the state belongs to. Empty before the first attempt. */
  attemptId: string;
  /** WKS-FR-XDBM: the stream's recorded base branch, which is the source. */
  baseBranch: string;
  /** WKS-FR-AMWE: the revision the author's confirmation pinned. */
  baseRevision: string;
  semanticTurns: number;
  /** The turn's own words, where the state is `escalated`. */
  reason: string;
  /** The typed refusal, where the state is `failed`. */
  failure: string;
  requestedAt: string;
  updatedAt: string;
  /** The commits the stream was missing at the request. */
  missingCommits: StreamUpdateCommit[];
  escalation?: GraduationEscalation | null;
  /** Set where the state is `conflicted`. */
  conflicts: StreamMergeConflict[];
  /** Set where the state is `updated`. */
  updatedPaths: string[];
  decisions: StreamMergeDecision[];
}

/** WKS-FR-VQRD: whether an update of this stream is working now. */
export function isUpdateRunning(
  record: StreamUpdateRecord | null | undefined,
): boolean {
  return record?.state === "running";
}

/** WKS-FR-VQRD: whether the update rests on something only the author answers. */
export function updateWaitsOnAuthor(
  record: StreamUpdateRecord | null | undefined,
): boolean {
  return record?.state === "escalated";
}

/** WKS-FR-DPNM: whether a new update of the stream may start from this one. */
export function isUpdateRetryable(
  record: StreamUpdateRecord | null | undefined,
): boolean {
  return (
    record?.state === "conflicted" ||
    record?.state === "cancelled" ||
    record?.state === "failed"
  );
}

/** WSS-FR-GTQL: whether the row must offer the author something to do. */
export function updateNeedsAuthor(
  record: StreamUpdateRecord | null | undefined,
): boolean {
  return updateWaitsOnAuthor(record) || isUpdateRetryable(record);
}

/**
 * WSS-FR-HZVQ: whether **Update stream** is enabled for this stream.
 *
 * Only where the stream stands behind its base branch and holds no queued and
 * no active run. A stream that is up to date has nothing to bring in, and one a
 * run holds is being written by an agent.
 */
export function canUpdateStream(summary: WorkStreamSummary): boolean {
  return (
    summary.behindBase > 0 &&
    summary.queuedRunCount === 0 &&
    !summary.stream.busyRunId &&
    !summary.stream.isMissing &&
    summary.baseTipRevision.length > 0
  );
}

/** WSS-FR-XRHT: whether an update of this stream is in force. */
export function isReconciling(summary: WorkStreamSummary): boolean {
  return isUpdateRunning(summary.update);
}

/**
 * WKS-FR-FQLS: where a running update has reached.
 *
 * `turn` is zero once the update has settled, so a surface reading this alone
 * tells an update that is working from one that has stopped.
 */
export interface WorkStreamUpdateProgress {
  projectKey: string;
  streamId: string;
  /** What a surface reads that turn's agent activity by. */
  attemptId: string;
  strategy: StreamUpdateStrategy;
  /** Which semantic turn has begun, or 0 once the update has settled. */
  turn: number;
  turnsMax: number;
  /** Project-relative paths this turn is reconciling. */
  reconcilingPaths: string[];
}

/** WKS-FR-YLBX: what the author reads once about a stream the sweep removed. */
export interface RemovedStreamNotice {
  streamId: string;
  name: string;
  branch: string;
  /** WKS-FR-VYIW: the branch is still in the repository. */
  branchSurvives: boolean;
}

/** The typed refusals the stream operations answer with. */
export const STREAM_ERRORS = {
  notAGitRepository: "not_a_git_repository",
  baseBranchRequired: "base_branch_required",
  nameTaken: "stream_name_taken",
  nameInvalid: "stream_name_invalid",
  /** WKS-FR-HRUZ: the branch exists, and it names no live stream. */
  branchExists: "stream_branch_exists",
  creationFailed: "stream_creation_failed",
  cleanupFailed: "stream_cleanup_failed",
  unknownStream: "unknown_stream",
  busy: "stream_busy",
  dirty: "stream_dirty",
  baseDirty: "base_dirty",
  missing: "stream_missing",
  baseNotCheckedOut: "base_not_checked_out",
  unmerged: "stream_unmerged",
  hasRuns: "stream_has_runs",
  /** WKS-FR-OVLQ: the stream's working copy is the project's active worktree. */
  active: "stream_active",
  /** GRB-FR-JIRD: one merge or update of one repository runs at a time. */
  mergeInProgress: "merge_in_progress",
  /** GRD-FR-XHSE: a branch moved after a pull was handed off. */
  mergeBranchMoved: "merge_branch_moved",
  /** GRD-FR-JSBE: a working copy holds uncommitted work, so nothing was applied. */
  mergeDirtySide: "merge_dirty_side",
  /** GRD-FR-JSBE: another merge or update holds the repository. */
  mergeGuardHeld: "merge_guard_held",
  /** GRD-FR-JSBE: the application could not write the result. */
  mergeApplyFailed: "merge_apply_failed",
  /** WKS-FR-BPGM: the image preflight refusals a conflicting merge answers with. */
  vendorImageUnconfigured: "vendor_image_unconfigured",
  vendorImageInvalid: "vendor_image_invalid",
  vendorExecutionUnsupported: "vendor_execution_unsupported",
  dockerBackendUnverified: "docker_backend_unverified",
  /** GSU-FR-RQDS: Docker-in-Docker is enabled and its socket is not there. */
  dockerSocketUnavailable: "docker_socket_unavailable",
  /** GSU-FR-SQRC / DVC-FR-ETQN: the refusals of a dev container project. */
  devcontainerConfigMissing: "devcontainer_config_missing",
  devcontainerConfigInvalid: "devcontainer_config_invalid",
  devcontainerCliMissing: "devcontainer_cli_missing",
  dockerCliRequired: "docker_cli_required",
  devcontainerAgentCliMissing: "devcontainer_agent_cli_missing",
  /** WKS-FR-GKPX: a conflict a text turn cannot reconcile; nothing was written. */
  unsupportedConflict: "unsupported_conflict",
  /** GRB-FR-YPEX: the material an update turn reads could not be written. */
  artifactGenerationFailed: "artifact_generation_failed",
  /** WKS-FR-KFVJ: the base branch moved since the window read its revision. */
  staleBaseRevision: "stale_base_revision",
  /** GRB-FR-CLRO: three semantic turns of one update settled nothing. */
  updateAttemptsExhausted: "update_attempts_exhausted",
  /** WKS-FR-TSOA: an update of this repository already holds the update guard. */
  updateInProgress: "update_in_progress",
  /** GRB-FR-TXVL: the author stopped the update. Neither branch was changed. */
  updateCancelled: "update_cancelled",
  /** WKS-FR-QFTH: the application stopped while the update was running. */
  updateInterrupted: "update_interrupted",
  /** WKS-FR-DPNM / WKS-FR-CBXW: the update does not rest where the request needs it. */
  updateStateNotPermitted: "update_state_not_permitted",
  /** OAR-FR-BEIK: a change to archive holds an item the author did not decide. */
  changeHasPending: "change_has_pending",
  /** OAR-FR-QTBK: a change to archive cannot be archived. */
  changeNotArchivable: "change_not_archivable",
  /** OAR-FR-EUXZ: the archive of a change, or its commit, failed. */
  archiveFailed: "archive_failed",
} as const;

/** WKS-FR-MFDW: whether a branch is a work stream's. */
export function isStreamBranch(branch: string): boolean {
  return branch.startsWith("synthesis-work/stream/");
}

/** WKS-FR-CYAG: whether a run is holding this stream. */
export function isStreamBusy(stream: WorkStream): boolean {
  return Boolean(stream.busyRunId);
}

/** WKS-FR-WULF: what the work-streams-changed event carries. */
export interface WorkStreamsChangedPayload {
  projectKey: string;
}
