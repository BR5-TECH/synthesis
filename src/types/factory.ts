/**
 * The shapes of the Factory: the orchestrator (`FOR-factory-orchestrator.md`),
 * the decision inbox (`DIB-decision-inbox.md`), spend and limits
 * (`SPL-spend-and-limits.md`), and the HLD index (`HLI-hld-index.md`).
 *
 * Field names are camelCase, as the backend serializes them. Union
 * discriminants and enumeration values are snake_case strings.
 */
import type { FlowValidationReport } from "./core";
import type { BranchWriteGuard } from "./mainBranchWrite";
import type { GoScope, GoStep } from "./factoryGo";
import type { FlowOverlap } from "./flowPlan";
import type { DeliveryMilestone, DeliveryMilestones } from "./delivery";

/** FOR-FR-SPOQ: the autonomy level. */
export type FactoryLevel = "step" | "batch" | "next_gate";

/** FOR-FR-LPTX: the approval state of an item. */
export type FactoryApproval = "proposed" | "approved" | "scope_changed";

/** FOR-FR-BUXI: the status of an item that is not a milestone or an epic. */
export type FactoryItemStatus =
  | "not_approved"
  | "no_text"
  /** FOR-FR-RUMU: the item, or a container of it, is on the shelf. */
  | "shelved"
  | "waiting"
  | "ready"
  | "held"
  | "running"
  | "awaiting_author"
  | "failed"
  | "awaiting_merge"
  | "merged"
  | "dropped";

/** FOR-FR-VSBY: `adhoc` is an item that the author adds with no plan item. Its id is `AH-<n>`. */
export type FactoryItemKind = "feature" | "task" | "defect" | "adhoc";

/** FOR-FR-VZGN: the text of a task or a defect. */
export type TaskText =
  | { kind: "task"; taskId: string }
  | { kind: "openspec"; change: string };

/** FOR-FR-KNKB: the roles whose agent profile an item can override. */
export type FactoryProfileRole = "implementation" | "review";

/** FOR-FR-PQUQ: an open issue outside the plan. */
export interface ExternalWait {
  title: string;
  url: string;
}

/** FMR-FR-LXII: how a finished task merges. */
export type MergeRule = "ask" | "when_green";

/** FOR-FR-YVJQ: what a shelf entry is about. */
export type ShelfTarget = { kind: "item"; itemId: string } | { kind: "hld_feature"; featureId: string };

/** FOR-FR-YVJQ. */
export interface ShelfEntry {
  target: ShelfTarget;
  note: string | null;
  /** `YYYY-MM-DD`: the day to look at the entry again. */
  until: string | null;
  at: string;
}

/** FOR contract surface: `FactoryItem`. */
export interface FactoryItem {
  itemId: string;
  kind: FactoryItemKind;
  /** FOR-FR-VSBY: the name of an ad-hoc item. Null for a plan item. Absent from an older backend's answer. */
  name?: string | null;
  approval: FactoryApproval;
  approvedAt: string | null;
  taskText: TaskText | null;
  taskBranch: string | null;
  /** Run ids in start order. */
  runs: string[];
  status: FactoryItemStatus;
  /** FOR-FR-LNWX: item ids, in edge document order. */
  waitsOn: string[];
  /** FOR-FR-PQUQ: the open issues outside the plan that the item waits for. */
  externalWaits: ExternalWait[];
  /** FOR-FR-PQUQ: the tracker gives the item, or a container of it, the Blocked status. */
  blockedOnTracker: boolean;
  heldFor: string[];
  /** FOR-FR-SDCO: who holds a held item, else null. Absent from an older backend's answer. */
  heldBy?: "author" | "maintainer" | null;
  /** FOR-FR-HLXI: only a free run slot is missing for the start. Absent from an older backend's answer. */
  waitsForSlot?: boolean;
  /** FOR-FR-FJZW: the author started the item already. Absent from an older backend's answer. */
  startAccepted?: boolean;
  /** FOR-FR-GCCA: its run was discarded, so only the author starts it again. Absent from an older backend's answer. */
  waitsAfterDiscard?: boolean;
  /** The link entries of the item, its own or its feature's. */
  hld: string[];
  /** HLI-FR-RIGY: the names of the HLD parts that the item links, also by a link in the HLD. */
  linked: string[];
  offHld: boolean;
  /** FOR-FR-DQWM: GitHub reports the item as done, so it is not work of the Factory. */
  deliveredOutside: boolean;
  /** The effective autonomy level. */
  level: FactoryLevel;
  profiles: { implementation: string | null; review: string | null };
  /** FOR-FR-YIZH: the latest run of a task or a defect. Null where it has no run. */
  latestRun: FactoryLatestRun | null;
  /** FMR-FR-FWGM: the merge state of an item that awaits its merge, else null. Absent from an older backend's answer. */
  merge?: MergeState | null;
  /** FMR-FR-HXTN: who merged it through the application, else null. */
  mergedBy?: "rule" | "author" | null;
}

/** FMR-FR-RXVB, FMR-FR-FKHC: why a pull request is not green. */
export type MergeReason =
  | "checks_pending"
  | "mergeability_unknown"
  | "assistance_works"
  | "review_not_ready"
  | "no_checks"
  | "check_failed"
  | "checks_unreadable"
  | "behavior_unclear"
  | "changes_requested"
  | "conflict"
  | "branch_behind"
  | "head_moved"
  | "blocked_by_github"
  | "merge_refused"
  | "no_pull_request"
  | "pull_request_closed";

/** FMR contract surface: `MergeState`. */
export interface MergeState {
  state: "green" | "pending" | "not_green";
  /** The commit that the state was computed for. */
  head: string | null;
  reasons: { code: MergeReason; detail: string | null }[];
  /** The rule that applies to the item now. */
  rule: MergeRule;
}

/** FOR-FR-AXWL: the item after an approval or a revoke, and why GitHub did not take its status. */
export interface ApprovalAnswer extends FactoryItem {
  statusError?: { code: string; message: string };
}

/** FOR-FR-MNAD: what the Ready status does for an item now. `status` is the name of the option. */
export interface ReadyEffect {
  status: string | null;
  approves: boolean;
  startsRun: boolean;
}

/** FOR-FR-YIZH: the phase of a run. */
export type FactoryRunPhase = "work" | "review" | "proof";

/** FOR-FR-YIZH: the latest run of an item. `proof` is the POD proof state, or null. */
export interface FactoryLatestRun {
  runId: string;
  /** The run state of `GRD-graduation.md`. */
  state: string;
  pass: number;
  phase: FactoryRunPhase;
  proof: "attached" | "missing" | null;
  /** FOR-FR-YIZH: the state of the pull request of the run (RPR-FR-AWLL), or null where it has none. */
  pullRequest?: "open" | "merged" | "closed" | null;
}

/** FOR-FR-QJMR: who paused new runs. */
export type FactoryPauseReason = "author" | "agent" | "cost_gate" | "failure";

export interface FactoryPause {
  reason: FactoryPauseReason;
  at: string;
}

/** FOR-FR-NZVU: the role slots, each an agent id or null. */
export interface FactoryRoles {
  planning: string | null;
  floor: string | null;
  reconcile: string | null;
  architecture: string | null;
}

export type FactoryRoleSlot = keyof FactoryRoles;

/** FOR-FR-BBHQ: one step of a queue change. */
export type QueueStep =
  | { kind: "add_edge"; from: string; to: string }
  | { kind: "remove_edge"; from: string; to: string }
  /** FOR-FR-PQUQ: an issue outside the plan, by its address. */
  | { kind: "add_external_blocker"; itemId: string; url: string }
  | { kind: "remove_external_blocker"; itemId: string; url: string }
  | { kind: "set_priority"; itemId: string; priority: FactoryPriority }
  | { kind: "set_release"; itemId: string; release: string | null }
  | { kind: "move"; itemId: string; containerId: string };

export type QueueChange = QueueStep[];

/** The plan priority of an item. An absent priority is `normal`. */
export type FactoryPriority = "high" | "normal" | "low";

/** FOR-FR-STSU: a queue proposal of an agent that waits for a decision. */
export interface QueueProposal {
  id: string;
  change: QueueChange;
  agentId: string;
  commentRef: string;
  planRevision: string;
  at: string;
}

/** FOR contract surface: `FactoryState`. */
export interface FactoryState {
  planRevision: string;
  autonomy: { project: FactoryLevel; items: { itemId: string; level: FactoryLevel }[] };
  mergeRule: { project: MergeRule; features: { itemId: string; rule: MergeRule }[] };
  /** FOR-FR-YVJQ. */
  shelf: ShelfEntry[];
  /** FOR-FR-TNRU: each Go that is not complete. */
  gos: { scope: GoScope; step: GoStep; error: string | null }[];
  paused: FactoryPause | null;
  items: FactoryItem[];
  /** FOR-FR-TXHL: task and defect ids in queue order. */
  order: string[];
  queueProposals: QueueProposal[];
  /** FOR-FR-OBVS: the tasks of the features that are not all in the plan. */
  unpublished: UnpublishedTask[];
  roles: FactoryRoles;
}

/** FOR-FR-KZHC: a task that belongs to a feature and is not in the plan yet. */
export interface UnpublishedTask {
  featureId: string;
  taskId: string;
  /** FOR-FR-HJIP: the tasks and the plan items that must merge first. */
  after: string[];
  /** FOR-FR-JWAH: the plan item, where it exists and the action that made it did not end. */
  itemId: string | null;
}

/** FOR contract surface: `TaskOrder`. */
export interface TaskOrder {
  taskId: string;
  after: string[];
}

/** FOR contract surface: `FeatureTasksAnswer`. */
export interface FeatureTasksAnswer {
  tasks: { taskId: string; itemId: string | null }[];
  complete: boolean;
  /** FOR-FR-JWAH: the failure that stopped the action. */
  error: { code: string; message: string; taskId: string | null } | null;
  /** FOR-FR-AXWL: the first status that GitHub did not take. */
  statusError: { code: string; message: string } | null;
}

/** FOR-FR-MSQP: the scope of an autonomy level. */
export type FactoryAutonomyScope = { kind: "project" } | { kind: "item"; itemId: string };

/** FOR-FR-RGWB. */
export interface FactoryHold {
  itemId: string;
  until: string[];
}

export interface StartResult {
  started: string[];
  /** FOR-FR-FJZW: accepted starts that wait for a free slot. Absent from an older backend's answer. */
  queued?: string[];
  held: string[];
  refused: { itemId: string; reason: string }[];
}

/** FOR-FR-DBTP. */
export interface QueuePreview {
  order: string[];
  /** FOR-FR-TNQM: every overlap of the plan after the change. */
  overlaps: FlowOverlap[];
  addedOverlaps: FlowOverlap[];
  removedOverlaps: FlowOverlap[];
  approvalsReset: string[];
}

/** FOR-FR-EXVF. */
export interface FeatureStories {
  text: string;
  source: "file" | "issue";
  path: string | null;
}

/** PSS-FR-MOQI: one component of the program. */
export interface FactoryComponent {
  name: string;
  path: string;
}

/** FOR-FR-KQRA: the Factory settings with defaults applied. */
export interface FactorySettings {
  /** Project-relative paths. Null while unset (HLI-FR-MNWL). */
  hldPaths: string[] | null;
  components: FactoryComponent[];
  roles: FactoryRoles;
  proofOfDelivery: boolean;
  /** MNT-FR-RWWD: the Maintainer acts on events. Absent from an older backend's answer. */
  maintainerActs?: boolean;
  autonomy: FactoryLevel;
  mergeRule: MergeRule;
  itemAutonomy: { itemId: string; level: FactoryLevel }[];
}

/** DIB contract surface: the kind of an inbox item. */
export type InboxKind =
  | "run_question"
  | "failed_run"
  | "cost_gate"
  | "request_question"
  | "conflict"
  | "go"
  | "hld_hunk"
  | "queue_proposal"
  | "focus_proposal"
  | "follow_up"
  | "drift"
  | "merge";

/** DIB-FR-JBAS. */
export type InboxGroup = "blocks_work" | "approvals" | "merges";

/** DIB-FR-ZAAZ: the recommended answer, with its reason in one line. */
export interface InboxRecommendation {
  answer: "accept" | "dismiss";
  reason: string;
  /** DIB-FR-EEKX: what the author saw, as a hash. It goes back with the answer. */
  basis: string;
}

/** DIB-FR-XORQ: what a rejection of an item does. */
export interface InboxReject {
  /** The count of the tasks that it archives. */
  archives: number;
  /** The count of the plan items that it puts on the shelf. */
  shelves: number;
  /** What the author saw, as a hash. It goes back with the rejection. */
  basis: string;
}

/** DIB-FR-WLAM: what a go item waits for. */
export interface InboxGo {
  scope: GoScope;
  /** The items to approve. */
  approves: string[];
  /** The items that can start. */
  starts: string[];
  /** The count of the tasks that are not in the plan. */
  withoutTask: number;
  /** DIB-FR-LREH: what a package makes. Null for work of the plan, and absent from an older backend. */
  makes?: PackageKind | null;
  /** INB-FR-PJWW: the ticket that a package takes into the plan. */
  ticket?: number | null;
}

/** MPR-FR-SDHR: what a package makes. */
export type PackageKind = "feature" | "defect" | "task";

/** DIB-FR-EEKX: the result of one accepted recommendation. */
export interface AcceptedRecommendation {
  id: string;
  result: "applied" | "refused";
  error: { code: string; message: string } | null;
}

/** DIB contract surface: `InboxItem`. */
export interface InboxItem {
  id: string;
  kind: InboxKind;
  group: InboxGroup;
  title: string;
  itemId: string | null;
  itemIds: string[];
  featureIds: string[];
  runId: string | null;
  /** DIB-FR-PGHP: a follow-up names its id here. */
  proposalRef: { kind: "plan" | "prompt" | "queue" | "focus" | "follow_up" | "drift"; id: string; /** For a plan proposal alone. */ discussionId?: string | null } | null;
  /** DIB-FR-HYGC, DIB-FR-LREH: the name of the source of a request from outside. */
  from?: string | null;
  /** DIB-FR-HYGC: on a request question alone. */
  request?: { id: string; discussionId: string; questions: number };
  /** DIB-FR-QWEN: on a conflict alone. */
  conflict?: { open: number; suggested: number };
  /** DIB-FR-UZID: on a drift item alone. */
  drift?: { oldText: number; missingWork: number; missingTest: number; yourCall: number; small: number; toPlan: number };
  askedBy: string | null;
  waitingCount: number;
  since: string;
  /** DIB-FR-OVFP: on a merge item alone, the verdict of the last review (`ready` or `revise`). */
  reviewVerdict?: string | null;
  /** DIB-FR-OVFP: on a merge item alone, the count of review verdicts. */
  reviewCount?: number | null;
  /** DIB-FR-OVFP / POD-FR-IRCO: on a merge item alone, whether the proof of delivery is saved. */
  proofAttached?: boolean | null;
  /** DIB-FR-OVFP: on a merge item alone, the state of the pull request of the latest run. Null where it has none. */
  pullRequestState?: "open" | "closed" | null;
  /** DIB-FR-WLAM: on a go item alone. Absent for the rows of a plan proposal that are in no package. */
  go?: InboxGo;
  /** DIB-FR-OVFP: on a merge item alone. */
  merge?: MergeState;
  /** DIB-FR-ZAAZ. */
  recommendation?: InboxRecommendation;
  /** DIB-FR-XORQ. Absent where the author can not reject the item. */
  reject?: InboxReject;
  /**
   * DIB-FR-VRDP: RFC 3339 UTC. On a run question alone, the instant at which
   * the wait of the agent that asked ends, while it waits. Otherwise `null`.
   */
  liveUntil?: string | null;
}

/** SPL contract surface: the scope of a spend or a limit. */
export type SpendScope =
  | { kind: "project" }
  | { kind: "milestone"; itemId: string }
  | { kind: "release"; name: string };

export interface SpendLimit {
  money: number | null;
  tokens: number | null;
}

/** SPL contract surface: `Spend`. */
export interface Spend {
  scope: SpendScope;
  tokens: { input: number; output: number };
  money: number | null;
  currency: "USD" | null;
  runs: number;
  runsWithoutMoney: number;
  limit: SpendLimit | null;
  reached: boolean;
}

/** HLI contract surface: what a part of the HLD is. */
export type HldPartKind = "section" | "feature" | "requirement";

/** HLI contract surface: one part of an HLD file. `key` is the name that a ticket uses (HLI-FR-QYDF). */
export interface HldPart {
  key: string;
  kind: HldPartKind;
  requirementId: string | null;
  title: string;
  section: string | null;
  line: number;
  level: number | null;
  textHash: string;
  /** HLI-FR-EKPW: the ticket references that a person wrote in the part. */
  tickets: string[];
}

export interface HldFile {
  path: string;
  component: string | null;
  missing: boolean;
  parts: HldPart[];
}

/** HLI contract surface: `HldIndex`. `legacyIds` says that a conversion applies (HLI-FR-WQSZ). */
export interface HldIndex {
  files: HldFile[];
  duplicates: { id: string; path: string; line: number }[];
  legacyIds: boolean;
}

/** HLI contract surface: `HldTrace`. `feature.id` is the name of the part. */
export interface HldTrace {
  feature: { id: string; title: string; path: string; line: number; textHash: string };
  /** HLI contract surface: the status of FOR, or null where the Factory holds no status for the item. */
  items: { itemId: string; kind: string; name: string; status: FactoryItemStatus | null }[];
  tasks: { itemId: string; taskText: TaskText }[];
  runs: { itemId: string; runId: string; state: string }[];
  commits: { itemId: string; commit: string }[];
}

/** HLI-FR-LWSD: what the author decided for a part. */
export type HldPartDecision = "no_ticket" | "gap";

/** HLI-FR-PFNE: one finding of the last check. */
export interface HldCheckFinding {
  kind: "no_ticket" | "partial" | "disagrees";
  part: string;
  ticket?: string;
  text: string;
}

/** HLI contract surface: `HldGaps`. Each `featureId` is the name of a part. */
export interface HldGaps {
  /** HLI-FR-KMWT: the gaps. */
  unplanned: string[];
  changedSincePlanned: { featureId: string; itemIds: string[] }[];
  offHld: string[];
  /** HLI-FR-AZCB: names in links that match no part. */
  unknownCitations: { featureId: string; itemIds: string[] }[];
  /** Each part with a link. */
  linked: { featureId: string; itemIds: string[] }[];
  decisions: { part: string; decision: HldPartDecision }[];
  missingDecisions: string[];
  findings: HldCheckFinding[];
  checkedAt: string | null;
  changedSections: string[];
}

/** HLC-FR-WJMA: what a conversion takes an ID as. */
export type HldIdKind = "feature" | "requirement";

/** HLC contract surface: the kind that the author gives an ID. */
export interface HldIdChoice {
  id: string;
  kind: HldIdKind;
}

/** HLC contract surface: `HldConversion`, the preview. */
export interface HldConversion {
  basis: string;
  ids: { id: string; kind: HldIdKind; path: string; title: string; name: string | null }[];
  tickets: { itemId: string; name: string; before: string[]; after: string[] }[];
  specifications: string[];
  hldFiles: string[];
  noTicket: { id: string; name: string; specifications: string[] }[];
  unconverted: { id: string; reason: "no_title" | "name_taken" | "not_written" }[];
}

/** HLC contract surface: `HldConversionResult`. */
export interface HldConversionResult {
  tickets: number;
  specifications: number;
  hldFiles: number;
  failures: { target: string; reason: string }[];
  unconverted: HldConversion["unconverted"];
}

/** TCV-FR-UNQH: the status of a coverage check, which the backend computes. */
export type CoverageStatus = "enough" | "gaps" | "cut";

/** TCV-FR-GRJP, TCV-FR-KGXZ: one answer. `sources` holds task ids and specification paths. */
export interface CoverageAnswer {
  state: "covered" | "partial" | "not_covered" | "asks_nothing";
  sources: string[];
  evidence: string;
  missing: string;
}

/** TCV contract surface: `TaskCoverage`. */
export interface TaskCoverage {
  featureId: string;
  status: CoverageStatus;
  /** TCV-FR-YRVD: the ticket or a task changed after the check. */
  old: boolean;
  at: string;
  agent: string;
  requirements: (CoverageAnswer & { id: string; kind: "scenario" | "criterion" | "quality" | "story" | "part"; title: string })[];
  other: (CoverageAnswer & { text: string })[];
  /** TCV-FR-TNLP: the tasks that serve no requirement. */
  unused: string[];
  tasks: { id: string; kind: "task" | "openspec"; itemId: string | null; name: string }[];
  notJudged: { itemId: string; name: string }[];
}

/** The typed error of the Factory operations. `key` names a settings key (PSS-FR-YIKN). */
export interface FactoryError {
  code: string;
  message: string;
  key?: string;
  report?: FlowValidationReport;
  /** MBW-FR-YSMC: on `main_branch_write_unconfirmed`, the guard of the branch that needs the confirmation. */
  guard?: BranchWriteGuard | null;
}

/**
 * DSR-FR-RRDA: a milestone with its release. The field is optional here, so
 * this file reads an answer of a backend that does not send it yet.
 */
export type ReleasedMilestone = DeliveryMilestone & { release?: string | null };

/** DSR-FR-RRDA: the milestones answer with its list of releases. */
export type ReleasedMilestones = DeliveryMilestones & { releases?: string[] };

/** The payloads of the Factory events. */
export interface FactoryChangedPayload {
  revision: string;
}
export interface FactoryInboxChangedPayload {
  count: number;
}
export interface FactorySpendChangedPayload {
  scopes: SpendScope[];
}

/** FDS-FR-WLNJ: the surface of a Factory discussion. */
export type FactorySurface =
  | "floor"
  | "roadmap"
  | "feature"
  | "change_request"
  | "batch"
  | "run"
  | "failure"
  | "merge"
  | "reconcile"
  | "intake";

/** FDS contract surface: `FactoryTarget`, the `factory` kind of a discussion target. */
export interface FactoryDiscussionTarget {
  kind: "factory";
  surface: FactorySurface;
  subject: string | null;
}

/** FDS-FR-ZAOO: what the author selected on the surface when a comment was posted. */
export interface FactorySelection {
  itemId?: string;
  /** An unpublished task of the feature of the surface. */
  draftId?: string;
  featureId?: string;
  runId?: string;
  story?: string;
  scenario?: string;
  findingId?: string;
}

/**
 * TAB-FR-RHHY: the subject of a Factory tab. Each kind is identified by its
 * subject alone, so a second open of the same subject focuses the open tab.
 */
export type FactoryTabTarget =
  /** RMP-FR-KSLV: the roadmap proposal tab, by the id of its discussion. */
  | { kind: "roadmap"; discussionId: string; subject: string | null }
  /** RMP-FR-DNBG: the feature tab of one proposal row. */
  | { kind: "feature"; discussionId: string; rowKey: string }
  /** RMP-FR-VHAE: the feature tab of a feature that is in the plan. */
  | { kind: "plan_feature"; itemId: string }
  /** CRA-task-approval.md: the task of one item. */
  | { kind: "change_request"; itemId: string }
  /** FRT-factory-run-tab.md: one run. */
  | { kind: "run"; runId: string }
  /** MGD-merge-decision.md: the merge of one task. */
  | { kind: "merge"; itemId: string }
  /** RCT-reconcile-tab.md: the one Reconcile tab. */
  | { kind: "reconcile" }
  /** RQT-request-tab.md: one request from outside. */
  | { kind: "request"; requestId: string }
  /** CFP-conflict-panel.md: the one tab of the conflicts. */
  | { kind: "conflicts" }
  /** DRV-drift-review.md: the differences of one drift check. */
  | { kind: "drift"; checkId: string };

/** CMS-FR-WRGQ: the `run_start_proposal` attachment of an agent's comment. */
/** CMS-FR-LHGM: the inbox items that the agent shows as decision cards. */
export interface DecisionCardsReference {
  kind: "decisionCards";
  /** 1 to 3 items, each with its title at the time of the comment. */
  items: { inboxId: string; title: string }[];
}
export interface WorkQueueReference {
  /** CMS-FR-ZTEP: the agent showed the implementation queue. */
  kind: "workQueue";
}
export interface RunStartProposalReference {
  kind: "runStartProposal";
  /** The plan items and the ad-hoc items, in queue order. */
  itemIds: string[];
}
