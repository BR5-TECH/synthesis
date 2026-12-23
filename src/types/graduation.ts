/**
 * What a graduation run is, as the frontend reads it
 * (`../../specifications/core/GRD-graduation.md`).
 *
 * Every shape here mirrors what the backend serialises. Nothing is derived from
 * a state name or an elapsed time: a surface renders what the record says.
 */

import type { AssistRestReason, RunAssist } from "./assist";
import type { GraduationObservability } from "./graduationObservability";
import type { GraduationLogStream } from "./graduationLogs";
import type { CliDiagnostic, DraftOpenspecChange, GraduationOpenspec } from "./openspec";
import type {
  PlanRestFields,
  PlanRestReason,
  PlanUpdateRefusalCause,
  ReviewFindingKind,
} from "./planUpdates";

/** GRD-FR-QJHM: the eleven states a run stands in. */
export type GraduationRunState =
  /** Waiting for its stream. */
  | "queued"
  /** A work turn holds the stream. */
  | "working"
  /** A review turn is judging what the work turn wrote. */
  | "reviewing"
  /** GRD-FR-YTVE: the work is committed; the proof turn writes the proof of delivery (POD). */
  | "proving"
  /** An escalation, or a review that did not settle, waits on the author. */
  | "awaiting_author"
  /** A condition the author clears. */
  | "blocked"
  /** Stopped, or resting on a retryable failure. */
  | "interrupted"
  /** GRD-FR-WTGN: the work is done; its pull request is made or open. */
  | "waiting"
  /** Terminal: the work is committed on the stream. */
  | "completed"
  /** Terminal. */
  | "discarded"
  /** Terminal. */
  | "failed";

/** GRD-FR-QJHM: the three states a run never leaves. */
export const TERMINAL_RUN_STATES: readonly GraduationRunState[] = [
  "completed",
  "discarded",
  "failed",
];

/**
 * GRD-FR-BNTC: the states in which a run holds its queue. A run holds it from
 * its first dispatch until it is completed or discarded, so a run at rest holds
 * it as a run at work does, and a failed run holds it until it is discarded.
 * `holdsItsQueue` names the kinds of run that a failure frees.
 */
export const QUEUE_HOLDING_STATES: readonly GraduationRunState[] = [
  "working",
  "reviewing",
  "proving",
  "blocked",
  "awaiting_author",
  "interrupted",
  "waiting",
  "failed",
];

/** The states in which an agent turn runs, or a condition stops one that ran. */
export const AGENT_WORK_STATES: readonly GraduationRunState[] = [
  "working",
  "reviewing",
  "proving",
  "blocked",
];

/** GRD-FR-FTBQ: the prompt a run answers, as it stood at capture. */
export interface CapturedGraduationInput {
  draftId: string;
  /** The draft's name at capture. */
  draftName: string;
  /** The whole text of the draft's one prompt at capture. */
  prompt: string;
  promptChecksum: string;
  capturedAt: string;
}

/** One response an agent proposed for a question it asked. */
export interface GraduationProposedResponse {
  answer: string;
  summary: string;
  description: string;
}

/** GXD-FR-HGSU: one recorded question, at its stable position. */
export interface GraduationEscalationQuestion {
  /** 1-based, stable, assigned in the order the questions arrived. */
  position: number;
  question: string;
  /** 0 to 3; empty where no fixed response suits. */
  options: GraduationProposedResponse[];
}

/** GXD-FR-XPUR: which turn an answered escalation is delivered into. */
export type GraduationEscalationOrigin =
  | "work"
  | "review"
  | "semantic_merge";

/** One answer the author gave, at the position of the question it answers. */
export interface EscalationAnswerInput {
  position: number;
  answer: string;
  summary: string;
  /** GXD-FR-BJYT: the author's note beside a chosen response, where one was written. */
  note?: string;
}

/**
 * ESU-FR-PPLP: how the agent raised an escalation. `envelope` is the
 * `escalation_required` answer of a turn, `result` is the `escalate_to_user`
 * field of a review result, and `tool` is a call of the served escalation
 * tool while the turn runs.
 */
export type GraduationEscalationRoute = "envelope" | "result" | "tool";

/** GXD-FR-HGSU: what a run in `awaiting_author` is waiting for. */
export interface GraduationEscalation {
  reason: string;
  questions: GraduationEscalationQuestion[];
  origin: GraduationEscalationOrigin;
  raisedAt: string;
  /** How the agent raised it. Absent means `envelope`. */
  route?: GraduationEscalationRoute;
  /**
   * GXD-FR-QPXW / GXD-FR-SDJY: RFC 3339 UTC. The instant at which the wait of
   * a tool-form escalation ends. Present only while the agent's call waits.
   */
  liveUntil?: string;
}

/** GRL-FR-VIAT: how serious a finding is. */
export type ReviewSeverity = "critical" | "major" | "minor";

/** GRL-FR-VIAT: one problem, stated once. */
export interface ReviewFinding {
  /** GRL-FR-FZAB: `R<pass>.<n>`; absent on a finding recorded before it had one. */
  id?: string | null;
  severity: ReviewSeverity;
  description: string;
  /** Project-relative; may name a path that does not exist yet. */
  affectedFiles: string[];
  correction: string;
  /** OPU-FR-EPXL: `work` or `plan`; `work` where it is absent. */
  kind?: ReviewFindingKind | null;
}

/** GRL-FR-AXSN: what a review says about one finding that was open. */
export interface PriorCheck {
  id: string;
  status: "resolved" | "unresolved";
  /** What is still wrong, where the finding is unresolved. */
  note?: string | null;
}

/** GRL-FR-ADGD: where one finding of a run stands. */
export type FindingStatus = "open" | "resolved" | "advisory";

/** GXD-FR-MCKO: one entry of a run's findings ledger. */
export interface FindingRecord {
  /** The pass of the review that found it. */
  pass: number;
  finding: ReviewFinding;
  status: FindingStatus;
  unresolvedCount: number;
  /** The note of the latest unresolved answer. */
  note?: string | null;
}

/** GRL-FR-VIAT: the two verdicts. */
export type ReviewOutcome = "ready" | "revise";

/**
 * GRD-FR-PUXO: why a run stopped. `retryable_failure` is a stop whose cause was
 * not recorded.
 */
export type GraduationInterruptionReason =
  | "author_pause"
  | "application_shutdown"
  | "project_changed"
  | "retryable_failure"
  | "log_persistence_failed"
  | "execution_abandoned"
  | "execution_timeout"
  | "agent_exited"
  | "agent_terminated"
  | "unreadable_answer"
  | "launch_failed"
  | "exchange_failed";

/** GRD-FR-XVUD: why an interrupted run stopped and what it waits for. */
export interface GraduationInterruption {
  reason: GraduationInterruptionReason;
  at: string;
  /** A short, author-facing explanation. Never a credential, never content. */
  detail: string;
  resumeRequestedAt?: string | null;
}

/** GRD-FR-QJHM: what blocks a run, and the act that clears it. */
export interface GraduationBlocker {
  code: string;
  message: string;
  /** What the author does about it, in their own terms. */
  clearsBy: string;
  /**
   * GRU-FR-LBPR: which consecutive attempt this code blocked the run on,
   * counted from one. A record written before this field existed reads as zero,
   * which renders as no attempt at all.
   */
  attempt: number;
  /** OFP-FR-TBHX: the OpenSpec code under an OpenSpec blocker. */
  cause?: string | null;
  /** OFP-FR-EOAD: the CLI state of an OpenSpec blocker, where it carries one. */
  detail?: string | null;
  /** OFP-FR-TBHX: the CLI diagnostics of an OpenSpec blocker. Never logged. */
  diagnostics?: CliDiagnostic[] | null;
}

/**
 * GRD-FR-SKLO / GRD-FR-PYJN: why a run in `awaiting_author` is at rest without
 * an escalation or a blocker. A run with a rest is not a run whose pass budget
 * is spent.
 */
export type GraduationRestReason =
  | "total_time_limit"
  | "checks_not_passed"
  | AssistRestReason
  | PlanRestReason;

/** GRL-FR-CPXI / GRL-FR-TYRV: why the check gate refused a work answer. */
export type GraduationCheckCause =
  | "record_missing"
  | "checks_unfinished"
  | "checks_red"
  | "work_failed";

/** GRD-FR-PYJN: one check that did not pass, as the rest names it. */
export interface GraduationRestCheck {
  name: string;
  finished: boolean;
  /** Null where the check did not end. */
  exitStatus: number | null;
}

/**
 * GRD-FR-SKLO / GRD-FR-PYJN / OPU-FR-UOYJ: the record of a rest for the
 * author. The plan fields stand on the plan rests alone.
 */
export interface GraduationRest extends PlanRestFields {
  reason: GraduationRestReason;
  /** When the run came to rest. */
  at: string;
  /** `total_time_limit`: the total time limit the run rested under, in milliseconds. */
  limitMs?: number;
  /** `total_time_limit`: the used total time when the run came to rest, in milliseconds. */
  usedMs?: number;
  /**
   * `checks_not_passed`: the cause of the last refusal of the check gate.
   * `plan_update_invalid`: the cause of the last refusal of a plan update.
   */
  cause?: GraduationCheckCause | PlanUpdateRefusalCause;
  /** `checks_not_passed`: each check that did not pass; empty where the answer held no record. */
  checks?: GraduationRestCheck[];
  /** OPU-FR-UOYJ: origin `review`: every finding of the verdict, in order. */
  findings?: ReviewFinding[] | null;
}

/** GRD-FR-SKLO: a rest on the total time limit, with its two times. */
export interface TotalTimeLimitRest extends GraduationRest {
  reason: "total_time_limit";
  limitMs: number;
  usedMs: number;
}

/** GRD-FR-PYJN: a rest on checks that did not pass, with its cause and checks. */
export interface ChecksNotPassedRest extends GraduationRest {
  reason: "checks_not_passed";
  cause: GraduationCheckCause;
  checks: GraduationRestCheck[];
}

/** A run that ended on a failure. */
export interface GraduationFailure {
  code: string;
  message: string;
  retryable: boolean;
}

/** GXD-FR-GMDI: what a stopped run is continued from. */
/**
 * GRL-FR-ARPX: how many passes a run takes where the project configures no
 * pass budget of its own (PSS-FR-WPKS).
 *
 * A run that has been dispatched carries its own bound in the checkpoint
 * (GXD-FR-PWYD), so the surfaces read `passBoundOf` rather than this constant.
 * This is what they render before the first dispatch has set one.
 */
export const DEFAULT_PASS_BUDGET = 2;

/**
 * GXD-FR-PWYD / GRU-FR-FZCN: the highest pass this run may take.
 *
 * The bound the run's own budget window holds, which the loop recomputes from
 * the project's settings at every dispatch. A run that has not been dispatched
 * yet holds no window, and reads as the default budget.
 */
export function passBoundOf(run: GraduationRun): number {
  const limit = run.checkpoint?.passLimit ?? 0;
  return limit > 0 ? limit : DEFAULT_PASS_BUDGET;
}

/** GXD-FR-NWSL: one entry of a run's decision ledger. */
export interface GraduationDecision {
  question: string;
  answer: string;
  summary: string;
  note?: string | null;
  /** `work`, `review`, `merge_work`, `merge_review` or `semantic_rebase`. */
  turn: string;
  /** The pass the turn asked in. */
  pass: number;
}

export interface GraduationCheckpoint {
  /** The pass the run stands at, counted from one. */
  pass: number;
  /**
   * GXD-FR-GMDI: the pass this run's current budget window starts from.
   *
   * Continue after an exhausted budget moves it to the next pass, so the run
   * repeats no completed pass (GRL-FR-XBUE).
   */
  passFloor?: number;
  /**
   * GXD-FR-PWYD: the highest pass the current window allows. Zero, or absent,
   * before the run's first dispatch, which is no bound yet.
   */
  passLimit?: number;
  /** What the working copy holds against the base commit. */
  changedPaths: string[];
  /** What the repository's ignore rules kept out of that change set. */
  hiddenPaths: string[];
  /** How many more of those there were than the record carries. */
  hiddenPathsOmitted: number;
  /** GRL-FR-GQAB: what the next work turn is to act on. */
  loopInstruction?: string | null;
  pendingEscalationAnswers: EscalationAnswerInput[];
  /**
   * GXD-FR-NWSL: the run's decision ledger, in the order the author gave the
   * answers. Absent on a record written before the ledger existed.
   */
  decisions?: GraduationDecision[];
  /** GXD-FR-MCKO: the findings ledger. Absent on a record written before it. */
  findings?: FindingRecord[];
  verdictRefusals: number;
  /** GXD-FR-TJRV: the phase the run resumes at. */
  resumePart?: "work" | "review" | "proof" | null;
  /** GXD-FR-GBBC: the vendor session a resumed turn continues. */
  resume?: { vendor?: string | null } | null;
  /** GRL-FR-QZFB: the code of the blocker last raised. */
  blockedCode?: string | null;
  /** GRL-FR-QZFB: how many times in a row that code was raised. */
  blockAttempts: number;
  /**
   * GRL-FR-BVTS: the check gate the loop saved before it dispatched its next
   * step. Present while a check correction is under way.
   */
  checkGate?: Record<string, unknown> | null;
}

/** GRS-FR-WFWD: how far one of a run's two log streams stands. */
export interface GraduationStreamIndex {
  stream: GraduationLogStream;
  latestSequence: number;
  recordCount: number;
  durableThroughSequence: number;
  byteLength: number;
  segments: Array<{
    phaseId: string;
    pass: number | null;
    firstSequence: number;
    lastSequence: number;
    recordCount: number;
  }>;
}

/** GRS-FR-EYNU: what failed, and the act that clears it. */
export interface GraduationLogFailure {
  kind: "write" | "read";
  code: string;
  stream: GraduationLogStream;
  message: string;
  at: string;
  stoppedSequence?: number | null;
  byteOffset?: number | null;
  pendingRecordIds: string[];
}

/** GRS-FR-CGSP: whether the run's streams are being written. */
export interface GraduationLogPersistence {
  status: "healthy" | "failed";
  failure?: GraduationLogFailure | null;
  pendingCount: number;
  updatedAt: string;
}

/** GRS-FR-CGSP: what the run record holds about its logs. It holds no payload. */
export interface GraduationLogIndexes {
  logStorageVersion: number;
  activity: GraduationStreamIndex;
  structured: GraduationStreamIndex;
  persistence: GraduationLogPersistence;
  lastReadFailure?: GraduationLogFailure | null;
}

/**
 * GRD-FR-HQPD: what a run does with work standing uncommitted in its stream
 * when its turn comes.
 *
 * The author chooses it when the run is enqueued, so a run that waits behind
 * another needs no decision of theirs at the moment it starts.
 */
export type StandingWork = "keep" | "commit" | "commit_and_push";

/** GRD-FR-KDWA: what the standing-work step of one run did. */
export interface StandingWorkOutcome {
  /** The revision the standing work was committed as, where it committed one. */
  commit?: string | null;
  /** Whether the remote took the stream branch. Absent where none was asked. */
  pushed?: boolean | null;
  /** GRD-FR-PXVJ: why the remote did not take it. The run is not stopped by it. */
  pushFailure?: { code: string } | null;
}

/** GRD-FR-BSNI: where a direct run works, pinned when the author confirmed. */
export interface DirectTarget {
  /** Absolute path of the pinned worktree. */
  worktreePath: string;
  worktreeName: string;
  /** The branch the worktree held at confirmation. */
  branch: string;
}

/** GRD-FR-XRDY: why a queued direct run is not dispatched. */
export interface TargetHold {
  code: "target_branch_changed" | string;
  /** The branch the run pinned. */
  expectedBranch: string;
  /** The branch the worktree holds now; absent when detached or gone. */
  actualBranch?: string | null;
}

/** GSU-FR-MZGD: what the active worktree says about a direct start. */
export interface DirectGraduationPreflight {
  worktreePath: string;
  worktreeName: string;
  /** Absent when the worktree is detached. */
  branch?: string | null;
  isDetached: boolean;
  /** The work stream the worktree is the working copy of, if it is one. */
  stream?: { streamId: string; streamName: string; busyRunId?: string | null } | null;
  /** Every uncommitted path, complete. */
  dirtyPaths: string[];
}

/** RPR-FR-AWLL: the state of a run's pull request. `closed` is closed with no merge. */
export type RunPullRequestState = "open" | "merged" | "closed";

/** RPR-FR-AWLL: the pull request a run ended in. */
export interface RunPullRequest {
  number: number;
  url: string;
  state: RunPullRequestState;
  head: string;
  base: string;
  /** RFC 3339 UTC. */
  createdAt: string;
  /** RFC 3339 UTC: when the state was last read. */
  stateCheckedAt: string;
}

/** RPR contract: why a completed run made no pull request. A typed code, never free text. */
export type PullRequestNote =
  | "no_remote"
  | "not_github"
  | "no_token"
  | "push_failed"
  | "create_failed"
  | "archive_refused";

/** RPR-FR-INSP: what `get_run_pull_request`, `refresh_run_pull_request` and `create_run_pull_request` answer. */
export interface RunPullRequestStatus {
  /** RPR-FR-SRXY: recorded once, when the run was enqueued. */
  targetBranch: string;
  pullRequest: RunPullRequest | null;
  prNote: PullRequestNote | null;
}

/** RPR-FR-GXVM: what `refresh_stream_pull_requests` answers. */
export interface StreamPullRequestRefresh {
  /** How many pull request states could not be read. */
  unread: number;
}

/** GRD-FR-KZPT: how a merge run's result reaches the base branch. */
export type GraduationMergePublication =
  | { kind: "uncommitted" }
  | { kind: "commit"; message: string };

/** GRD-FR-KZPT: what either side did to one path Git could not merge. */
export interface GraduationMergeConflict {
  /** Project-relative. */
  path: string;
  /** `created` | `updated` | `deleted` | `unchanged`. */
  baseChange: string;
  streamChange: string;
}

/** GRD-FR-AQNW: what an applied merge put on the base branch. */
export interface GraduationMergeResult {
  /**
   * Whether the result was left uncommitted, committed, or — for a pull run's
   * rebase — replayed onto the upstream (GRD-FR-PRBZ). `already_merged` is a
   * run whose base branch got the stream some other way (GRD-FR-YQXE).
   */
  published: "uncommitted" | "commit" | "rebased" | "already_merged";
  /** The merge commit, where the publication committed, or the rebased tip. */
  commit?: string | null;
  /** Project-relative. */
  mergedPaths: string[];
}

/** GRD-FR-SQXC: one restart of the merge on the tips that stood then. */
export interface GraduationMergeRestart {
  at: string;
  /** The pass that follows the restart. */
  pass: number;
  previousBaseTip: string;
  previousStreamTip: string;
  baseTip: string;
  streamTip: string;
  /** Project-relative: the paths that lost the work of the run. */
  redoPaths: string[];
}

/**
 * GRD-FR-MRNQ: what makes a run a merge run.
 *
 * A merge run is the only durable record of a stream merge Git could not
 * settle. It has no draft, so `name` is its title wherever a draft run shows
 * its draft's name (GRD-FR-VCTH).
 */
export interface GraduationMergeData {
  /** `Merge <stream name>`, or `Pull <upstream> into <branch>` (GRD-FR-VCTH). */
  name: string;
  streamBranch: string;
  baseBranch: string;
  baseTip: string;
  streamTip: string;
  mergeBase: string;
  snapshotCommit: string;
  publication: GraduationMergePublication;
  /** Every path the Git merge changes against the base tip. */
  changedPaths: string[];
  /** The paths Git could not merge. */
  unresolvedPaths: string[];
  conflicts: GraduationMergeConflict[];
  /** GRD-FR-SQXC: oldest first. A record without the field reads as none. */
  restarts?: GraduationMergeRestart[];
  /** Written when the merge is applied (GRD-FR-AQNW). */
  result?: GraduationMergeResult | null;
  /** GRD-FR-PLSB: present on a pull run alone. */
  pull?: GraduationPullSubject | null;
}

/** GRD-FR-PLSB: what makes a merge run a pull run. */
export interface GraduationPullSubject {
  /** The local branch, which is the run's base branch. */
  branch: string;
  /** The source ref's short name, which is the run's stream branch. */
  upstream: string;
  /** GRD-FR-PLSB: the kind of ref the run brings in. Absent reads as `upstream`. */
  source?: "upstream" | "default_branch";
  /** The absolute path of the worktree that holds the local branch. */
  worktreePath: string;
  strategy: "merge" | "rebase";
}

/**
 * GRD-FR-UUGP / GRL-FR-FRNJ: a title and a description a pull request can
 * reuse.
 */
export interface RunSummary {
  /** One line, never blank. */
  title: string;
  /** Markdown, never blank. */
  description: string;
}

/** GRD-FR-HMDW: what a PR summary run describes. */
export type PrSummaryMode = "diff" | "combine";

/** GRD-FR-MACY: one run summary a `combine` run captured at enqueue. */
export interface PrSummaryInput {
  runId: string;
  title: string;
  description: string;
}

/** GRD-FR-KAKU: what makes a run a PR summary run, and what it records. */
export interface PrSummaryData {
  /** `Summarize <head>`: the run's title (GRD-FR-JAUJ). */
  name: string;
  head: string;
  base: string;
  mode: PrSummaryMode;
  /** GRD-FR-TYVT: pinned at the first dispatch. */
  headTip?: string | null;
  mergeBase?: string | null;
  /** GRD-FR-MACY: in landing order; `combine` mode only. */
  inputs: PrSummaryInput[];
  /** GRD-FR-SWHW: written when the run completes. */
  result?: RunSummary | null;
}

/** GRD-FR-PXQN: the work of a completed run is on a branch. */
export interface Landing {
  branch: string;
  /** The full object id the branch must reach. */
  commit: string;
  /** RFC 3339 UTC. */
  at: string;
}

/** GRD-FR-BHFP: the kind of a completed run of a branch. */
export type CompletedRunKind = "draft" | "direct";

/** GRD-FR-BHFP: one completed run whose work is on a branch. */
export interface BranchCompletedRun {
  runId: string;
  title: string;
  draftId: string;
  draftName: string;
  kind: CompletedRunKind;
  landing: Landing;
  runSummary?: RunSummary | null;
}

/**
 * RSG-FR-JKVA: the backend a live turn runs on. An agent CLI names its vendor.
 * A protocol agent backend names its record, its protocol and its transport.
 */
export type LiveBackend =
  | { kind: "cli"; vendor: string }
  | {
      kind: "protocol";
      backendId: string;
      name: string;
      protocol: "acp" | "a2a";
      transport: string;
    };

/** GRD-FR-GGNZ / GXD-FR-LTVQ: the turn of a run that is dispatched now. */
export interface LiveTurn {
  /** `work`, `review`, `merge_work`, `merge_review` and the other turn kinds. */
  turnKind: string;
  backend: LiveBackend;
  /** RSG-FR-CHUQ: true while the turn can take steering. */
  steerable: boolean;
  /**
   * GXD-FR-IOWL / RSG-FR-MOJT: `prompt` for a protocol agent backend, and
   * `on_read` for a CLI whose agent reads the messages at its next tool call.
   * A record of an earlier version holds none, which reads as `prompt`.
   */
  delivery?: "prompt" | "on_read";
}

/** GXD-FR-PQRM: one option of a pending permission, in the agent's order. */
export interface PendingPermissionOption {
  optionId: string;
  name: string;
  /** `allow_once`, `allow_always`, `reject_once` or `reject_always`. */
  kind: string;
}

/** GXD-FR-PQRM / GRD-FR-AZER: one permission request that waits for the author. */
export interface PendingPermission {
  id: string;
  title: string;
  kind: string;
  /** Relative to the workspace root. */
  paths: string[];
  command?: string | null;
  options: PendingPermissionOption[];
  requestedAt: string;
}

/** RST-FR-MWAE: how a steering message reaches the agent. */
export type SteeringMode = "interrupt" | "after_step";

/** RST-FR-TIYN: the states of a steering entry. */
export type SteeringState = "queued" | "delivered" | "withdrawn" | "undelivered";

/** GRD-FR-GGNZ / RST-FR-ODKU: one entry of the run's steering log. */
export interface SteeringEntry {
  id: string;
  text: string;
  mode: SteeringMode;
  state: SteeringState;
  turnKind: string;
  pass: number;
  submittedAt: string;
  deliveredAt?: string | null;
}

/** RNF contract surface: the level of an agent note. */
export type AgentNoteLevel = "info" | "warning";

/** RNF-FR-SNBO: the states of an agent note. */
export type AgentNoteState = "new" | "acknowledged";

/** RNF contract surface: `AgentNote`, one note of a run agent (RNF-FR-MJFJ). */
export interface AgentNote {
  /** RNF-FR-HNES: `n1`, `n2`, … */
  id: string;
  level: AgentNoteLevel;
  /** Text of an agent. Every surface renders it as escaped text. */
  text: string;
  turnKind: string;
  pass: number;
  /** RFC 3339 UTC. */
  at: string;
  state: AgentNoteState;
  acknowledgedAt?: string | null;
}

/** RNF contract surface: the kind of a follow-up. */
export type FollowUpKind = "task" | "defect";

/** RNF-FR-DWOT: the states of a follow-up. */
export type FollowUpState = "proposed" | "accepted" | "dismissed";

/** RNF contract surface: `FollowUpDecision`. */
export type FollowUpDecision = "accept" | "dismiss";

/** RNF contract surface: `FollowUp`, one follow-up a run agent proposes (RNF-FR-MJFJ). */
export interface FollowUp {
  /** RNF-FR-HNES: `f1`, `f2`, … */
  id: string;
  kind: FollowUpKind;
  title: string;
  description: string;
  reason: string;
  turnKind: string;
  pass: number;
  /** RFC 3339 UTC. */
  at: string;
  state: FollowUpState;
  decidedAt?: string | null;
  /** RNF-FR-OBWT: the draft that the accept created. */
  draftId?: string | null;
  /** RNF-FR-GWOJ: the feature that the draft is a change request of. */
  changeRequestFeatureId?: string | null;
}

export interface GraduationRun {
  id: string;
  /**
   * GRD-FR-PZAK: the stream this run runs in. It outlives the stream. Empty for
   * a direct run on an ordinary worktree.
   */
  streamId: string;
  streamName: string;
  /** GRD-FR-BSNI: where a direct run works. Absent on a stream run. */
  directTarget?: DirectTarget | null;
  /** GRD-FR-XRDY: why dispatch is withheld from this queued direct run. */
  targetHold?: TargetHold | null;
  projectKey: string;
  state: GraduationRunState;
  /** GRD-FR-HQPD: chosen when the run was enqueued, applied at its dispatch. */
  standingWork: StandingWork;
  /** GRD-FR-RJFC: the message the commit that choice makes takes. */
  standingWorkMessage?: string | null;
  /** GRD-FR-KDWA: what that choice did. Written at the first dispatch. */
  standingWorkOutcome?: StandingWorkOutcome | null;
  input: CapturedGraduationInput;
  /** GRD-FR-YBUM: the revision this run is measured from. */
  baseCommit?: string | null;
  /** The revisions this run created, in order. */
  commits: string[];
  autoStart: boolean;
  /**
   * GRD-FR-BNTC: the run was dispatched before. A queued run that was holds its
   * queue while it waits to be dispatched again.
   */
  dispatched?: boolean;
  /** GRD-FR-JOFE: where the author filed it. Independent of `state`. */
  archived: boolean;
  archivedAt?: string | null;
  /** RPR-FR-DKQQ: the branch the pull request of a stream run targets. Absent where the run has no pull request end. */
  targetBranch?: string | null;
  /** RPR-FR-AWLL: the pull request the run ended in. */
  pullRequest?: RunPullRequest | null;
  /** RPR-FR-WWSJ: why the run ended with a push only. */
  prNote?: PullRequestNote | null;
  /** GRD-FR-MRNQ: present on a pull run alone. */
  merge?: GraduationMergeData | null;
  /** GRD-FR-KAKU: present on a PR summary run alone. */
  prSummary?: PrSummaryData | null;
  /** GRD-FR-LKGC: present on a propose run alone. */
  openspec?: GraduationOpenspec | null;
  /** GRD-FR-UUGP: the run summary of a completed draft run's `ready` review. */
  runSummary?: RunSummary | null;
  /** GRD-FR-PXQN: empty until the run's work is on a branch. */
  landings?: Landing[];
  /** POD contract: the proof of delivery. Absent from an older backend's answer, which reads as `off`. */
  proof?: ProofRecord | null;
  /** FOR-FR-TFKN: the stage overrides of the Factory item, kept for the whole run. Absent until the run is first dispatched. */
  stageOverrides?: Record<string, string> | null;
  /** GRD-FR-RVXK: one entry per revert of the run. */
  reverts?: Landing[];
  workTurns: number;
  reviewTurns: number;
  checkpoint: GraduationCheckpoint;
  logs: GraduationLogIndexes;
  observability: GraduationObservability;
  escalation?: GraduationEscalation | null;
  blocker?: GraduationBlocker | null;
  interruption?: GraduationInterruption | null;
  /**
   * GRD-FR-UTTX: the used total time, in milliseconds: the execution time of
   * every turn the run dispatched. Waiting time is not added.
   */
  turnTimeUsedMs?: number;
  /** GRD-FR-SKLO: present while the run is at rest on the total time limit. */
  rest?: GraduationRest | null;
  restartedFromRunId?: string | null;
  /** GRD-FR-VKEN: the completed run that this send-back run corrects. */
  sentBackFromRunId?: string | null;
  failure?: GraduationFailure | null;
  /** GRD-FR-GGNZ: the steering log of the run. */
  steering?: SteeringEntry[];
  /** GRD-FR-GGNZ: present while a turn of the run is dispatched. */
  liveTurn?: LiveTurn | null;
  /** GXD-FR-CFSM: the backend of the latest work turn the run dispatched. */
  workBackend?: LiveBackend | null;
  /** AWK-FR-BVSO: assisted work on the pull request of the run. */
  assist?: RunAssist | null;
  /** GRD-FR-AZER: the permission requests that wait for the author. */
  pendingPermissions?: PendingPermission[];
  /**
   * RNF-FR-HEJN: the notes of the run agents, in the order of arrival. The
   * backend always sends the list; an older fixture can leave it out.
   */
  agentNotes?: AgentNote[];
  /** RNF-FR-HEJN: the follow-ups of the run agents, in the order of arrival. */
  followUps?: FollowUp[];
  createdAt: string;
  updatedAt: string;
}

/** POD contract: the state of the proof step of a run. */
export type ProofState = "off" | "pending" | "running" | "saved" | "missing";

/** POD-FR-VSOX: why a proof page is missing. */
export type ProofError =
  | "turn_failed"
  | "timed_out"
  | "launch_failed"
  | "proof_asked_question"
  | "file_missing"
  | "not_html"
  | "store_failed";

/** POD contract: `ProofRecord`, the `proof` of a run. */
export interface ProofRecord {
  state: ProofState;
  /** The source draft that keeps the proof of the run. */
  draftId?: string | null;
  /** Bytes; saved alone. */
  size?: number | null;
  /** Missing alone. */
  error?: ProofError | string | null;
}

/** POD-FR-PVYT, POD-FR-QNZY: the answer of `read_proof` and `read_draft_proof`. */
export interface ProofPage {
  html: string;
  size: number;
  /** The run that made the page. */
  runId: string;
  runName: string;
}

/** POD-FR-COMT: the state of the proof that a tab shows. */
export type ProofStatusState = "none" | "making" | "saved" | "missing" | "not_here";

/** POD contract: `ProofStatus`. */
export interface ProofStatus {
  state: ProofStatusState;
  /** Each state but `none`. */
  draftId?: string;
  /** The run of the stored proof, where the draft holds one. */
  runId?: string;
  /** Missing alone. */
  error?: ProofError | string;
}

/** GRD-FR-LGDV: the project's whole run order. */
export interface GraduationQueue {
  projectKey: string;
  /** Every run the project has made, in the project's run order. */
  runs: GraduationRun[];
}

/**
 * PSS-FR-JRWC: the project-wide limit of graduation runs. A positive integer,
 * or the named value `unlimited`, which is never an integer sentinel
 * (PSS-FR-FHQU).
 */
export type GraduationConcurrencyLimit = number | "unlimited";

/** GRD-FR-GRHC: what the project's slots hold now. */
export interface GraduationCapacity {
  limit: GraduationConcurrencyLimit;
  /** GRD-FR-KKKN: how many project slots are held. */
  inUse: number;
  /** GRD-FR-GRHC: the queued runs that wait for a project slot alone. */
  waitingForSlot: string[];
}

/** DRS-FR-18: what a draft's row is told about its run. */
export interface DraftGraduation {
  runId: string;
  state: GraduationRunState;
  /** DRS-FR-19: a non-terminal run holds the draft. */
  locked: boolean;
  /** DRS-FR-KQTW: a run of this draft committed and is not discarded. */
  graduated: boolean;
  /** DRS-FR-VHMB: the change a propose run writes, and the stream it lives on. */
  openspecChange?: DraftOpenspecChange | null;
}

/** GRD-FR-EFAU: what the queue-changed event carries. */
export interface GraduationQueueChangedPayload {
  projectKey: string;
  /** The stream whose queue changed; empty for an ordinary worktree's queue. */
  streamId: string;
  /** The worktree a direct run's queue belongs to; empty for a stream run. */
  worktreePath: string;
}

/** GRD-FR-EFAU: what the run-changed event carries. */
export interface GraduationRunChangedPayload {
  runId: string;
  state: GraduationRunState;
}

/** GRD-FR-QJHM: whether this state is one a run never leaves. */
export function isTerminalRun(state: GraduationRunState): boolean {
  return TERMINAL_RUN_STATES.includes(state);
}

/** GRD-FR-BNTC: whether a run in this state is holding its queue. */
export function holdsQueue(state: GraduationRunState): boolean {
  return QUEUE_HOLDING_STATES.includes(state);
}

/** Whether a run in this state is working, reviewing or blocked on its work. */
export function isAgentWork(state: GraduationRunState): boolean {
  return AGENT_WORK_STATES.includes(state);
}

/** GRD-FR-DPQX: whether a run in this state has done its work. */
export function isDoneState(state: GraduationRunState): boolean {
  return state === "completed" || state === "waiting";
}

/**
 * GRD-FR-DPQX: whether the work of a run is done: it is `completed` or
 * `waiting`, or a maintainer attempt works on its pull request.
 */
export function isWorkDone(run: GraduationRun): boolean {
  if (isDoneState(run.state)) return true;
  if (isTerminalRun(run.state)) return false;
  return Boolean(run.assist?.attempt) || (run.rest?.reason.startsWith("assist_") ?? false);
}
