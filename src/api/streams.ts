/**
 * Work streams and the graduation runs that work in them.
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { sharedRead } from "../state/sharedRead";
import { getWindowProjectId, invoke } from "./invoke";
import { decidedOn, type DecisionContext } from "../types/conversation";
import type {
  BranchCompletedRun,
  RemovedStreamNotice,
  AgentActivityPage,
  WorkStream,
  WorkStreamSummary,
  StreamUpdateRecord,
  StreamUpdateStrategy,
  EscalationAnswerInput,
  FollowUpDecision,
  DirectGraduationPreflight,
  GraduationCapacity,
  GraduationQueue,
  GraduationRun,
  ProofPage,
  ProofStatus,
  RunPullRequestStatus,
  StreamPullRequestRefresh,
  PrSummaryMode,
  StandingWork,
  GraduationLogCursor,
  GraduationCallDetail,
  GraduationLogOutline,
  GraduationLogPage,
  GraduationLogRowFilter,
  GraduationLogRowPage,
  GraduationLogPassScope,
  GraduationLogStream,
  SteeringEntry,
  SteeringMode,
} from "../types";

// --- Work streams (streams.rs / WKS-work-streams.md) -----------------------
//
// A work stream is a named branch and working copy the application owns.
// Graduation runs execute in one and commit onto it, so consecutive runs stack
// with no reconciliation between them.

/**
 * WKS-FR-KDXF: create a stream, or create nothing.
 */
export const createWorkStream = (name: string, baseBranch?: string) =>
  invoke<WorkStream>("create_work_stream", { name, baseBranch });

/** WKS-FR-SGCM: every live stream of the project, with what each holds. */
export const listWorkStreams = () =>
  invoke<WorkStreamSummary[]>("list_work_streams");

/** WKS-FR-YLBX: the notices of the open project. A read consumes none. */
export const listRemovedWorkStreams = () =>
  invoke<RemovedStreamNotice[]>("list_removed_work_streams");

/** WKS-FR-YLBX: drop one notice. */
export const dismissRemovedWorkStream = (streamId: string) =>
  invoke<void>("dismiss_removed_work_stream", { streamId });

/** WKS-FR-SGCM: one stream, or the typed `unknown_stream`. */
export const getWorkStream = (streamId: string) =>
  invoke<WorkStream>("get_work_stream", { streamId });

// --- Work stream update (base branch → stream) -----------------------------
//
// The opposite direction to a merge. Every one of these answers from the
// stream's own update record.

/**
 * WKS-FR-NRQT / WKS-FR-MJEB: bring a stream up to a pinned revision of the
 * branch it was created from.
 *
 * `baseRevision` is the revision the stream update window displayed. The
 * backend refuses with `stale_base_revision` where the recorded base branch has
 * left it, and changes nothing (WKS-FR-KFVJ).
 *
 * The update runs on its own and this answers at once with its record, in
 * `running`. What it settled is read from that record and never from this call.
 */
export const updateWorkStream = (
  streamId: string,
  strategy: StreamUpdateStrategy,
  baseRevision: string,
) =>
  invoke<StreamUpdateRecord>("update_work_stream", {
    streamId,
    strategy,
    baseRevision,
  });

/** WKS-FR-GYHF: what one stream's last update did, or nothing. */
export const getWorkStreamUpdate = (streamId: string) =>
  invoke<StreamUpdateRecord | null>("get_work_stream_update", { streamId });

/** WKS-FR-CBXW: the author's answers to an update that stopped to ask. */
export const answerWorkStreamUpdateEscalation = (
  streamId: string,
  answers: EscalationAnswerInput[],
) =>
  invoke<StreamUpdateRecord>("answer_work_stream_update_escalation", {
    streamId,
    answers,
  });

/**
 * WKS-FR-DPNM: run the update again, with three fresh semantic turns.
 *
 * The strategy and the pinned revision the record retains are what it runs on,
 * so a base branch that has moved since is refused rather than silently used.
 */
export const retryWorkStreamUpdate = (streamId: string) =>
  invoke<StreamUpdateRecord>("retry_work_stream_update", { streamId });

/** WKS-FR-LRAV: forget what an update settled. Neither branch is touched. */
export const clearWorkStreamUpdate = (streamId: string) =>
  invoke<void>("clear_work_stream_update", { streamId });

/**
 * WKS-FR-WEJK: stop the update of one stream.
 *
 * A stream with no update running is answered without an error. The update
 * itself answers `update_cancelled` and leaves both branches as they were.
 */
export const cancelWorkStreamUpdate = (streamId: string) =>
  invoke<void>("cancel_work_stream_update", { streamId });

/**
 * WKS-FR-EIBC: remove a stream, its branch and its working copy.
 *
 * `force` answers the unmerged refusal alone, and `discardUncommitted` answers
 * the `stream_dirty` refusal alone (WKS-FR-DBXN). Neither reaches the busy, the
 * has-runs, or the active-worktree refusal (WKS-FR-OVLQ).
 */
export const deleteWorkStream = (
  streamId: string,
  force: boolean,
  discardUncommitted = false,
) =>
  invoke<void>("delete_work_stream", { streamId, force, discardUncommitted });

/** WKS-FR-GQSU: the complete uncommitted path set of the stream's working copy. */
export const getWorkStreamUncommittedPaths = (streamId: string) =>
  invoke<string[]>("get_work_stream_uncommitted_paths", { streamId });

// --- Graduation (graduation.rs / GRD-graduation.md) ------------------------
//
// `dispatchGraduationTurn` and the run's commit are deliberately absent: each
// is an internal seam that launches an agent or writes into a working copy the
// author is not looking at (GXD-FR-DRFF).

/**
 * GSU-FR-ELZO: capture the task's prompt and enqueue a run on a work stream.
 *
 * `standingWork` answers GSU-FR-MLEJ: what the run does with work standing
 * uncommitted in that stream when its turn comes. It is recorded on the run and
 * applied at the dispatch, so the start reads no working copy.
 *
 * `standingWorkMessage` is what a commit that choice makes says (GRD-FR-RJFC).
 * `null` takes the run's own name.
 */
export const startGraduation = (
  taskId: string,
  streamId: string,
  standingWork: StandingWork,
  standingWorkMessage: string | null,
  // GSU-FR-MIVF: the change name of a propose run. `null` makes a task run.
  openspecChange: string | null,
) =>
  invoke<GraduationRun>("start_graduation", {
    taskId,
    streamId,
    standingWork,
    standingWorkMessage,
    openspecChange,
  });

/**
 * GRD-FR-HMDW: enqueue a PR summary run for the pull request from `head` into
 * `base`. A `combine` run is made from the run summaries of the runs whose work
 * is on `head` (GRD-FR-MACY). The typed refusals are `"unknown branch"`,
 * `pr_summary_active: <run-id>` (GRD-FR-JAUJ) and `no_run_summaries`.
 */
export const startPullRequestSummary = (
  head: string,
  base: string,
  mode: PrSummaryMode,
) => invoke<GraduationRun>("start_pull_request_summary", { head, base, mode });

/**
 * GRD-FR-BHFP: each completed run with a landing on `branch` whose commit the
 * branch tip reaches, oldest landing first. It writes nothing. A branch that
 * does not exist is refused with `"unknown branch"`.
 */
export const listBranchCompletedRuns = (branch: string) =>
  invoke<BranchCompletedRun[]>("list_branch_completed_runs", { branch });

/**
 * GSU-FR-PVFP: capture the task's prompt and enqueue a direct run on the
 * worktree and branch the author confirmed.
 *
 * The backend compares both with the active worktree and refuses, creating
 * nothing, where either has changed (GSU-FR-SZTZ).
 */
export const startDirectGraduation = (
  taskId: string,
  expectedWorktree: string,
  expectedBranch: string,
) =>
  invoke<GraduationRun>("start_direct_graduation", {
    taskId,
    expectedWorktree,
    expectedBranch,
  });

/** GSU-FR-MZGD: what the active worktree says about a direct start. */
export const preflightDirectGraduation = () =>
  invoke<DirectGraduationPreflight>("preflight_direct_graduation");

/** GRD-FR-LGDV: every run the project has made, in the project's run order. */
export const listGraduationQueue = sharedRead(
  () => invoke<GraduationQueue>("list_graduation_queue"),
  getWindowProjectId,
);

/**
 * GRD-FR-GRHC: the project's limit, the slots held, and the queued runs that
 * wait for a slot alone.
 */
export const getGraduationCapacity = () =>
  invoke<GraduationCapacity>("get_graduation_capacity");

/** GRD-FR-LGDV: one run's whole record. */
export const getGraduationRun = (runId: string) =>
  invoke<GraduationRun>("get_graduation_run", { runId });

/**
 * GRS-FR-RZXA: one page of one stream for one run, phase, and pass scope.
 *
 * The run timeline reads its steps through it. It is read-only and bounded to
 * one page.
 */
export const readGraduationLogs = (request: {
  runId: string;
  phaseId: string;
  pass: GraduationLogPassScope;
  stream: GraduationLogStream;
  cursor?: GraduationLogCursor | null;
  limit?: number | null;
  query?: string | null;
  /** GRS-FR-RNKT: the activity kinds to keep. Absent keeps every kind. */
  kinds?: string[] | null;
}) =>
  invoke<GraduationLogPage>("read_graduation_logs", {
    runId: request.runId,
    phaseId: request.phaseId,
    pass: request.pass,
    stream: request.stream,
    cursor: request.cursor ?? null,
    limit: request.limit ?? null,
    query: request.query ?? null,
    ...(request.kinds ? { kinds: request.kinds } : {}),
  });

/** The run, the phase and the pass scope that a read of the log window names. */
export interface GraduationLogScopeRequest {
  runId: string;
  phaseId: string;
  pass: GraduationLogPassScope;
}

/** GRS-FR-DZFW: one page of the rows of one scope (GLW-FR-LUQI, GLW-FR-ZPUH). */
export const readGraduationLogRows = (
  request: GraduationLogScopeRequest & {
    cursor?: GraduationLogCursor | null;
    limit?: number | null;
    query?: string | null;
    filter: GraduationLogRowFilter;
    protocol: boolean;
    /** GRS-FR-BZBG: the sequence of the call whose subagent is read. */
    parent?: number | null;
  },
) =>
  invoke<GraduationLogRowPage>("read_graduation_log_rows", {
    runId: request.runId,
    phaseId: request.phaseId,
    pass: request.pass,
    cursor: request.cursor ?? null,
    limit: request.limit ?? null,
    query: request.query ?? null,
    filter: request.filter,
    protocol: request.protocol,
    parent: request.parent ?? null,
  });

/** GRS-FR-MOSR: the steps, the calls and the counts of one whole scope. */
export const readGraduationLogOutline = (request: GraduationLogScopeRequest) =>
  invoke<GraduationLogOutline>("read_graduation_log_outline", {
    runId: request.runId,
    phaseId: request.phaseId,
    pass: request.pass,
  });

/** GRS-FR-XLMB: what one call ran and what came back. */
export const readGraduationCallDetail = (
  request: GraduationLogScopeRequest & { sequence: number },
) =>
  invoke<GraduationCallDetail>("read_graduation_call_detail", {
    runId: request.runId,
    phaseId: request.phaseId,
    pass: request.pass,
    sequence: request.sequence,
  });

/** DRS-FR-18: the run a task's row names, if it has one. */
export const getTaskGraduation = (taskId: string) =>
  invoke<GraduationRun | null>("get_task_graduation", { taskId });

/** GRD-FR-CYIB: the one operation behind both Continue and Resume. */
export const continueGraduationRun = (runId: string) =>
  invoke<GraduationRun>("continue_graduation_run", { runId });

/** GRD-FR-MDQZ: the author's own stop, while the run is doing agent work. */
export const pauseGraduationRun = (runId: string) =>
  invoke<GraduationRun>("pause_graduation_run", { runId });

/** GRD-FR-TKUR: whether a stream's queue may start this run. */
export const setGraduationAutoStart = (runId: string, enabled: boolean) =>
  invoke<GraduationRun>("set_graduation_auto_start", { runId, enabled });

/**
 * GRD-FR-RHNP: move one run within its own stream's queue.
 *
 * `expectedPosition` is the index the caller read. One that is stale is
 * refused rather than obeyed, so a listing read before another change landed
 * is told rather than acted on.
 */
export const reorderGraduationRun = (
  runId: string,
  expectedPosition: number,
  newPosition: number,
) =>
  invoke<GraduationQueue>("reorder_graduation_run", {
    runId,
    expectedPosition,
    newPosition,
  });

/** GXD-FR-BJYT: the author's answers, covering every recorded question. */
export const answerGraduationEscalation = (
  runId: string,
  answers: EscalationAnswerInput[],
  at?: DecisionContext,
) => invoke<GraduationRun>("answer_graduation_escalation", { runId, answers, ...decidedOn(at) });

/**
 * GXD-FR-DMEX / RSG-FR-VQDN: answer one pending permission of a run with the
 * chosen option. Refused with `permission_not_pending` or `unknown_option`.
 */
export const answerGraduationPermission = (runId: string, requestId: string, optionId: string) =>
  invoke<GraduationRun>("answer_graduation_permission", { runId, requestId, optionId });

/**
 * RST-FR-MWAE / RSG-FR-ZRVF: give the live turn of a run one steering message.
 * Refused with `text_empty`, `text_too_long`, `no_live_turn`,
 * `steering_unsupported` or `run_not_found`.
 */
export const steerGraduationTurn = (runId: string, text: string, mode: SteeringMode) =>
  invoke<SteeringEntry>("steer_graduation_turn", { runId, text, mode });

/**
 * RST-FR-WQFY / RSG-FR-FWUN: withdraw one queued steering message. Refused with
 * `not_queued`, `not_found` or `run_not_found`.
 */
export const withdrawGraduationSteering = (runId: string, steeringId: string) =>
  invoke<SteeringEntry>("withdraw_graduation_steering", { runId, steeringId });

/**
 * RNF-FR-SNBO: acknowledge one note of a run agent. Refused with
 * `unknown_note` or `run_not_found`.
 */
export const acknowledgeAgentNote = (runId: string, noteId: string) =>
  invoke<GraduationRun>("acknowledge_agent_note", { runId, noteId });

/**
 * RNF-FR-QDWK: make one task from a note of a run agent. Refused with
 * `unknown_note`, `note_has_task`, `run_not_found`, or a typed error of the
 * task storage (RNF-FR-VCXB).
 */
export const createNoteTask = (runId: string, noteId: string) =>
  invoke<GraduationRun>("create_note_task", { runId, noteId });

/**
 * RNF-FR-DWOT: accept or dismiss one follow-up of a run agent. Refused with
 * `unknown_follow_up`, `follow_up_decided`, `run_not_found`, or a typed error
 * of the task storage (RNF-FR-ALUP).
 */
export const decideFollowUp = (runId: string, followUpId: string, decision: FollowUpDecision, at?: DecisionContext, revision?: number) =>
  invoke<GraduationRun>("decide_follow_up", { runId, followUpId, decision, ...(revision === undefined ? {} : { revision }), ...decidedOn(at) });

/** GRD-FR-BLCR: revert the commits one completed run made, as new commits. */
export const revertGraduationRun = (runId: string) =>
  invoke<GraduationRun>("revert_graduation_run", { runId });

/** POD-FR-FBSH: `"restart proof step (run_id)"`, for a completed run whose proof is missing. */
export const restartProofStep = (runId: string) =>
  invoke<GraduationRun>("restart_proof_step", { runId });

/** POD-FR-PVYT: `"read proof (run_id)"`, the stored page that the run made. */
export const readProof = (runId: string) => invoke<ProofPage>("read_proof", { runId });

/** POD-FR-QNZY: `"read task proof (task_id)"`, the stored page of a task. */
export const readTaskProof = (taskId: string) => invoke<ProofPage>("read_task_proof", { taskId });

/** POD-FR-COMT: `"get task proof status (task_id)"`. */
export const getTaskProofStatus = (taskId: string) =>
  invoke<ProofStatus>("get_task_proof_status", { taskId });

/** POD-FR-JGGH: `"get change proof status (stream_id, change)"`. */
export const getChangeProofStatus = (streamId: string | null, change: string) =>
  invoke<ProofStatus>("get_change_proof_status", { streamId, change });

/** GRD-FR-EWTN: end a run without reverting anything it committed. */
export const discardGraduationRun = (runId: string, at?: DecisionContext) =>
  invoke<GraduationRun>("discard_graduation_run", { runId, ...decidedOn(at) });

/**
 * GRD-FR-ZAMI: a new run over a discarded run's captured prompt.
 *
 * GSU-FR-IRAC: the restart takes its own standing-work choice and message,
 * against the stream it names, rather than the ones the discarded run carried.
 */
export const restartGraduationRun = (
  runId: string,
  streamId: string,
  standingWork: StandingWork,
  standingWorkMessage: string | null,
) =>
  invoke<GraduationRun>("restart_graduation_run", {
    runId,
    streamId,
    standingWork,
    standingWorkMessage,
  });

/** GRD-FR-MXTR: a new run that corrects this run's work with the author's text. */
export const sendBackGraduationRun = (runId: string, instruction: string) =>
  invoke<GraduationRun>("send_back_graduation_run", { runId, instruction });

/** GRD-FR-JOFE: where the author filed a run. Independent of its lifecycle. */
export const archiveGraduationRun = (runId: string) =>
  invoke<GraduationRun>("archive_graduation_run", { runId });

export const unarchiveGraduationRun = (runId: string) =>
  invoke<GraduationRun>("unarchive_graduation_run", { runId });

/**
 * AGV-FR-10: one page of what an agent CLI did during a run.
 *
 * With no cursor the newest page, so a panel opened on a run that has been
 * working for an hour starts at the end rather than paging to it.
 */
export const readAgentActivity = (runId: string, after?: number) =>
  invoke<AgentActivityPage>("read_agent_activity", { runId, after });

// --- Run pull request (RPR-run-pull-request.md) ---------------------------
//
// A stream run ends in a pull request from the stream branch to the run's
// target branch. The three operations answer with the run's target branch, its
// pull request and its typed note.

/** RPR-FR-INSP: the target branch, pull request and note of a run. Writes nothing. */
export const getRunPullRequest = (runId: string) =>
  invoke<RunPullRequestStatus>("get_run_pull_request", { runId });

/** RPR-FR-ONCM: read the state of the run's pull request now. */
export const refreshRunPullRequest = (runId: string) =>
  invoke<RunPullRequestStatus>("refresh_run_pull_request", { runId });

/** RPR-FR-GXVM: read the pull request state of every stream now. */
export const refreshStreamPullRequests = () =>
  invoke<StreamPullRequestRefresh>("refresh_stream_pull_requests");

/**
 * RPR-FR-TPMQ: run the pull request end again for a completed run that holds no
 * open or merged pull request. The typed refusal `pull_request_not_applicable`
 * answers any other run.
 */
export const createRunPullRequest = (runId: string) =>
  invoke<RunPullRequestStatus>("create_run_pull_request", { runId });
