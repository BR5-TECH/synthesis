/**
 * The Factory operations: the orchestrator (`FOR-factory-orchestrator.md`),
 * the decision inbox (`DIB-decision-inbox.md`), spend and limits
 * (`SPL-spend-and-limits.md`), and the HLD index (`HLI-hld-index.md`).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type { Discussion } from "../types/comments";
import { decidedOn, type DecisionContext } from "../types/conversation";
import type { FactoryBrief, FactoryFocus } from "../types/factoryBrief";
import type { MaintainerAction } from "../types/maintainer";
import type { GoAnswer, GoPreview, GoScope, GoSeen } from "../types/factoryGo";
import type {
  ApprovalAnswer,
  ReadyEffect,
  TaskOrder,
  TaskText,
  FactoryAutonomyScope,
  FactoryDiscussionTarget,
  FactoryHold,
  FactoryItem,
  FactoryLevel,
  FactoryPauseReason,
  FactoryProfileRole,
  FactorySettings,
  FactoryState,
  FeatureStories,
  FeatureTasksAnswer,
  HldConversion,
  HldConversionResult,
  HldGaps,
  HldIdChoice,
  HldPartDecision,
  MergeReason,
  MergeRule,
  ShelfTarget,
  HldIndex,
  HldTrace,
  AcceptedRecommendation,
  InboxItem,
  InboxRecommendation,
  QueueChange,
  QueuePreview,
  Spend,
  SpendLimit,
  SpendScope,
  TaskCoverage,
  StartResult,
} from "../types/factory";

/** FOR: `"get factory state"`. */
export const getFactoryState = () => invoke<FactoryState>("get_factory_state");

/** FBR-FR-JZNK: `"get factory brief (since)"`. With no `since`, it counts from the last visit. */
export const getFactoryBrief = (since?: string) =>
  invoke<FactoryBrief>("get_factory_brief", { since: since ?? null });

/** FBR-FR-ESSI: `"mark factory brief seen (at)"`. */
export const markFactoryBriefSeen = (at: string) => invoke<void>("mark_factory_brief_seen", { at });

/** FBR-FR-BJEJ: `"set factory focus (focus)"`. Null removes the focus. */
export const setFactoryFocus = (focus: FactoryFocus | null) =>
  invoke<FactoryBrief>("set_factory_focus", { focus });

/** FBR-FR-LIII: `"decide focus proposal (proposal_id, decision)"`. */
export const decideFocusProposal = (proposalId: string, answer: "accept" | "reject", at?: DecisionContext) =>
  invoke<FactoryBrief>("decide_focus_proposal", { proposalId, decision: answer, ...decidedOn(at) });

/** HLI-FR-LWSD: `"decide hld part (part, decision)"`. A null decision removes it. */
export const decideHldPart = (part: string, decision: HldPartDecision | null) =>
  invoke<void>("decide_hld_part", { part, decision });

/** HLC-FR-RKXV: `"preview hld conversion (choices)"`. It writes nothing. */
export const previewHldConversion = (choices: HldIdChoice[]) =>
  invoke<HldConversion>("preview_hld_conversion", { choices });

/** HLC-FR-YSNH: `"apply hld conversion (choices, rejected, basis)"`. */
export const applyHldConversion = (choices: HldIdChoice[], rejected: string[], basis: string) =>
  invoke<HldConversionResult>("apply_hld_conversion", { choices, rejected, basis });

/** FOR-FR-QIHM: `"approve factory item (item_id, plan_revision)"`. */
export const approveFactoryItem = (itemId: string, planRevision: string) =>
  invoke<ApprovalAnswer>("approve_factory_item", { itemId, planRevision });

/** FOR-FR-WGVT: `"revoke factory approval (item_id)"`. */
export const revokeFactoryApproval = (itemId: string) =>
  invoke<ApprovalAnswer>("revoke_factory_approval", { itemId });

/** FOR-FR-MNAD: `"get ready effect (item_id)"`. */
export const getReadyEffect = (itemId: string) => invoke<ReadyEffect>("get_ready_effect", { itemId });

/** FOR-FR-SDXP: `"link task (item_id, change_request)"`. */
export const linkTaskText = (itemId: string, taskText: TaskText) =>
  invoke<FactoryItem>("link_task_text", { itemId, taskText });

/** FOR-FR-NVRM to FOR-FR-YVYL: `"create feature tasks (feature_id, plan_revision, order, approve)"`. */
export const addFeatureTasks = (
  featureId: string,
  planRevision: string,
  order: TaskOrder[],
  approve: boolean,
) => invoke<FeatureTasksAnswer>("add_feature_tasks", { featureId, planRevision, order, approve });

/** FOR-FR-GXWP: `"go feature tasks (feature_id, task_ids, approve)"`. */
export const goFeatureTasks = (featureId: string, taskIds: string[], approve: boolean) =>
  invoke<FeatureTasksAnswer>("go_feature_tasks", { featureId, taskIds, approve });

/** FOR-FR-UBZD: `"preview factory go (scope, order)"`. It writes nothing. */
export const previewFactoryGo = (scope: GoScope, order: TaskOrder[]) =>
  invoke<GoPreview>("preview_factory_go", { scope, order });

/** FOR-FR-MPXG: `"go factory (scope, plan_revision, seen, order, hold, merge_rule)"`. */
export const goFactory = (go: {
  scope: GoScope;
  planRevision: string;
  seen: GoSeen[];
  order: TaskOrder[];
  hold: FactoryHold[];
  mergeRule: MergeRule | null;
}, at?: DecisionContext) => invoke<GoAnswer>("go_factory", { ...go, ...decidedOn(at) });

/** FOR-FR-YVJQ: `"set factory shelf (target, entry)"`. A null entry takes it off the shelf. */
export const setFactoryShelf = (target: ShelfTarget, entry: { note: string | null; until: string | null } | null) =>
  invoke<FactoryState>("set_factory_shelf", { target, entry });

/** FMR-FR-FJRP: `"set factory merge rule (scope, rule)"`. A null rule removes the rule of a feature. */
export const setFactoryMergeRule = (scope: FactoryAutonomyScope, rule: MergeRule | null) =>
  invoke<FactoryState>("set_factory_merge_rule", { scope, rule });

/** FMR-FR-QHIS: `"merge factory item (item_id, expected_head, accept_reasons)"`. */
export const mergeFactoryItem = (itemId: string, expectedHead: string, acceptReasons: MergeReason[], at?: DecisionContext) =>
  invoke<FactoryItem>("merge_factory_item", { itemId, expectedHead, acceptReasons, ...decidedOn(at) });

/** FOR-FR-MSQP: `"set factory autonomy (scope, level)"`. A null level removes a milestone's own level. */
export const setFactoryAutonomy = (scope: FactoryAutonomyScope, level: FactoryLevel | null) =>
  invoke<FactoryState>("set_factory_autonomy", { scope, level });

/** FOR-FR-OEMA: `"start factory runs (item_ids, hold)"`. */
export const startFactoryRuns = (itemIds: string[], hold: FactoryHold[]) =>
  invoke<StartResult>("start_factory_runs", { itemIds, hold });

/** FOR-FR-EMCT: start a new run of a task on its task branch, in place of its current run. */
export const restartFactoryItem = (itemId: string, at?: DecisionContext): Promise<{ runId: string }> =>
  invoke<{ runId: string }>("restart_factory_item", { itemId, ...decidedOn(at) });

/** FOR-FR-KDSM: start a run that corrects the completed work of a task with the text of the author. */
export const sendBackFactoryItem = (itemId: string, instruction: string, at?: DecisionContext): Promise<{ runId: string }> =>
  invoke<{ runId: string }>("send_back_factory_item", { itemId, instruction, ...decidedOn(at) });

/** FOR-FR-QJMR: `"pause factory (reason)"`. */
export const pauseFactory = (reason: FactoryPauseReason) =>
  invoke<FactoryState>("pause_factory", { reason });

/** FOR-FR-CEUR: `"resume factory"`. */
export const resumeFactory = (at?: DecisionContext) => invoke<FactoryState>("resume_factory", decidedOn(at));

/** FOR-FR-KNKB: `"set factory item profile (item_id, role, profile)"`. */
export const setFactoryItemProfile = (
  itemId: string,
  role: FactoryProfileRole,
  profile: string | null,
) => invoke<FactoryItem>("set_factory_item_profile", { itemId, role, profile });

/** FOR-FR-EXVF: `"load feature stories (item_id)"`. */
export const loadFeatureStories = (itemId: string) =>
  invoke<FeatureStories>("load_feature_stories", { itemId });

/** FOR-FR-DBTP: `"preview queue change (change)"`. */
export const previewQueueChange = (change: QueueChange) =>
  invoke<QueuePreview>("preview_queue_change", { change });

/** FOR-FR-TCQT: `"apply queue change (change, plan_revision)"`. */
export const applyQueueChange = (change: QueueChange, planRevision: string) =>
  invoke<FactoryState>("apply_queue_change", { change, planRevision });

/** FOR-FR-JNZO: `"decide queue proposal (proposal_id, decision, plan_revision)"`. */
export const decideQueueProposal = (
  proposalId: string,
  decision: "accept" | "reject",
  planRevision: string,
  at?: DecisionContext,
) => invoke<FactoryState>("decide_queue_proposal", { proposalId, decision, planRevision, ...decidedOn(at) });

/** FOR-FR-KQRA: `"get factory settings"`. */
export const getFactorySettings = () => invoke<FactorySettings>("get_factory_settings");

/** FOR-FR-KQRA: `"set factory settings (settings)"`. */
export const setFactorySettings = (settings: FactorySettings) =>
  invoke<FactorySettings>("set_factory_settings", { settings });

/** FOR-FR-SDCO: `"release factory hold (item_id)"`. */
export const releaseFactoryHold = (itemId: string) => invoke<FactoryState>("release_factory_hold", { itemId });

/** MNT-FR-HXMV: `"list maintainer actions (run_id, since)"`. */
export const listMaintainerActions = (runId: string | null = null, since: string | null = null) =>
  invoke<MaintainerAction[]>("list_maintainer_actions", { runId, since });

/** DIB-FR-RPGJ: `"list factory inbox"`. */
export const listFactoryInbox = () => invoke<InboxItem[]>("list_factory_inbox");

/** DIB-FR-EEKX: `"accept inbox recommendations (items)"`, each with the answer that the author saw. */
export const acceptInboxRecommendations = (items: ({ id: string } & Pick<InboxRecommendation, "answer" | "basis">)[]) =>
  invoke<AcceptedRecommendation[]>("accept_inbox_recommendations", { items });

/** DIB-FR-YYFM: `"reject inbox item (id, basis)"`, with the reason in `at`. */
export const rejectInboxItem = (id: string, basis: string, at?: DecisionContext) =>
  invoke<void>("reject_inbox_item", { id, basis, ...decidedOn(at) });

/** SPL-FR-TNGS: `"load factory spend (scope)"`. */
export const loadFactorySpend = (scope: SpendScope) =>
  invoke<Spend>("load_factory_spend", { scope });

/** SPL-FR-OPOU: `"set factory limit (scope, limit)"`. */
export const setFactoryLimit = (scope: SpendScope, limit: SpendLimit | null, at?: DecisionContext) =>
  invoke<Spend>("set_factory_limit", { scope, limit, ...decidedOn(at) });

/** HLI-FR-WQSZ: `"load hld index"`. */
export const loadHldIndex = () => invoke<HldIndex>("load_hld_index");

/** HLI-FR-YBBI: `"load hld trace (feature_id)"`. */
export const loadHldTrace = (featureId: string) =>
  invoke<HldTrace>("load_hld_trace", { featureId });

/** HLI-FR-KMWT: `"load hld gaps"`. */
export const loadHldGaps = () => invoke<HldGaps>("load_hld_gaps");

/** TCV-FR-YUSN: `"load task coverage"`. */
export const loadTaskCoverage = () => invoke<TaskCoverage[]>("load_task_coverage");

/** FDS-FR-CNWP: `"open factory discussion (target)"`. */
export const openFactoryDiscussion = (target: FactoryDiscussionTarget) =>
  invoke<Discussion>("open_factory_discussion", { target });

/**
 * GSD-FR-UQZH: `"add factory adhoc item (task id, name, openspec change)"`. The
 * task start dialog adds the change as ad-hoc work for the factory and starts
 * no run. `openspecChange` is the change name of a propose choice, or null.
 */
export const addFactoryAdhocItem = (
  taskId: string,
  name: string,
  openspecChange: string | null = null,
) => invoke<FactoryItem>("add_factory_adhoc_item", { taskId, name, openspecChange });
