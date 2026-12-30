/**
 * The shapes of the planning conversation of the Map tab
 * (`MPR-map-plan-proposals.md`, Contract surface). Field names are the camelCase
 * names of the wire.
 */
import type { ProposalUpdateCounts } from "./proposalReferences";
import type { DiscussionTarget } from "./comments";

/** MPR-FR-CEKS: one node of the Map that a thread is about. */
export interface MapNodeRef {
  lens: "delivery" | "specifications";
  kind: "item" | "milestone" | "index" | "spec";
  id: string;
  /** The name shown to the author. It takes no part in a match. */
  label: string;
}

/** MPR-FR-QUYY: the four states of a row. */
export type MapPlanRowState = "waiting" | "accepted" | "rejected" | "failed";

/** MPR-FR-YLKL: why a row cannot be accepted yet, or for good. */
export interface MapPlanBlock {
  rowKey: string;
  reason: "waiting" | "rejected" | "failed";
  /** MPR-FR-MDEP: whether the row waits for its parent row or its milestone row. */
  on?: "parent" | "milestone";
}

/** MPR contract: a typed error of a row. */
export interface MapPlanRowError {
  code: string;
  message: string;
  /** GDP-FR-MSVS: the code of the error that stopped a `partial_edit`. */
  cause?: string;
  /** MPR-FR-MKZB: a retry can succeed. */
  retryable?: boolean;
  /** MPR-FR-RTGH: the field that changed on GitHub since the proposal, with its value where it is short. */
  conflict?: { field: string; current?: string };
}

/** MPR-FR-TVOR: what the attempts of a row wrote. */
export interface MapPlanRowProgress {
  firstAttemptAt?: string;
  /** GDP-FR-WIJB: the issue that a failed create made. */
  issue?: { number: number; url: string; nodeId: string; projectItem: boolean; parent: boolean };
  fieldsDone?: string[];
  updatedAtAfter?: string;
  /** MPR-FR-KYHC: as `approvalError` of the result, for a row that failed after its Status. */
  approvalError?: MapPlanRowError;
}

/** MPR contract: what an accepted row produced. */
export interface MapPlanRowResult {
  issueNumber?: number;
  issueUrl?: string;
  /** MPR-FR-CMLR, MPR-FR-MMLS: the milestone that a milestone row made or changed. */
  milestoneNumber?: number;
  milestoneUrl?: string;
  draftId?: string;
  appliedChanges?: unknown;
  /** MPR-FR-EDST: the names of the fields that the author edited at the accept. */
  editedFields?: string[];
  /** MPR-FR-KYHC: the row set the Ready status, and the item is not approved. */
  approvalError?: MapPlanRowError;
}

/** MPR-FR-YCHW: the fields of a new issue. */
export interface CreateIssueFields {
  title: string;
  body?: string;
  type?: string;
  milestone?: { number: number; title: string };
  /** MPR-FR-MDEP: another row of the proposal, a `create_milestone` row, by key. */
  milestoneRow?: string;
  /** An existing issue by number, or another row of the proposal by key. */
  parent?: { issue: number } | { row: string };
  labels: string[];
  /** MPR-FR-ZSCK: the release of a defect. */
  release?: string | null;
  /** MPR-FR-ZSCK: the plan priority. */
  priority?: "high" | "normal" | "low" | null;
  /** MPR-FR-ZSCK: the HLD feature ids that the item cites. */
  hld?: string[];
  /** MPR-FR-XTPU: the existing issue that the row takes into the plan, in place of a new one. */
  ticket?: TicketRef;
}

/** MPR-FR-XTPU: an issue of the repository as it was at the proposal. */
export interface TicketRef {
  number: number;
  url: string;
  title: string;
  body: string;
  type: string | null;
  labels: string[];
  milestone: { number: number; title: string } | null;
  parent: number | null;
  hld: string[];
  updatedAt: string;
  inPlan: boolean;
}

/** MPR-FR-GKOL: one changed field, as it was and as it would be. */
export interface RowChange {
  field:
    | "title"
    | "body"
    | "type"
    | "milestone"
    | "parent"
    | "labels"
    | "close"
    | "status"
    | "description"
    | "due"
    | "state"
    | "release"
    | "priority"
    | "hld"
    // MPR-FR-GVOD: a `modify_draft` row alone.
    | "name"
    | "after";
  before: unknown;
  after: unknown;
  /** Labels only: the names the change adds. */
  added?: string[];
  /** Labels only: the names the change removes. */
  removed?: string[];
  /** A close only: `completed` or `not_planned`. */
  reason?: string;
}

/** MPR-FR-FBSH: the fields of a change to a plan issue. */
export interface ModifyIssueFields {
  number: number;
  title: string;
  baseUpdatedAt: string;
  changes: RowChange[];
}

/** MPR-FR-CMLR: the fields of a new milestone. `due` is `YYYY-MM-DD`. */
export interface CreateMilestoneFields {
  title: string;
  description?: string;
  due?: string;
  /** MPR-FR-ZSCK: the release of the milestone. */
  release?: string | null;
}

/**
 * MPR-FR-MMLS, MPR-FR-MSTL: the fields of a change to a milestone: the fields
 * `title`, `description`, `due`, and `state`, with the count of its plan issues
 * at the proposal.
 */
export interface ModifyMilestoneFields {
  number: number;
  title: string;
  baseUpdatedAt: string;
  openIssues: number;
  closedIssues: number;
  changes: RowChange[];
}

/** MPR-FR-XPXP: the fields of a new task. */
export interface NewTaskFields {
  name: string;
  body: string;
  /** PPT-FR-JCPZ: the plan item that the task belongs to. */
  item?: ChangeItem;
  /** MPR-FR-SDHR: the key of the row of the same proposal that makes the feature. */
  parentRow?: string;
  /** MPR-FR-YQBK: what must merge first. */
  after?: OrderRef[];
}

/** PPT-FR-JCPZ: the plan item of a task. An older row carries no `kind`. */
export interface ChangeItem {
  id: string;
  name: string;
  kind?: "feature" | "task" | "defect";
}

/** MPR-FR-YQBK: a row of the proposal, a task that is not in the plan, or a task or a defect of the plan. */
export type OrderRef = { row: string } | { draft: string; name: string } | { item: string; name: string };

/** MPR-FR-GVOD: a change to a task that is not in the plan yet: `name`, `body`, and `after`. */
export interface ModifyTaskFields {
  draftId: string;
  name: string;
  item: ChangeItem;
  changes: RowChange[];
}

/** MPR-FR-GVOD: the drop of a task that is not in the plan yet. */
export interface DropTaskFields {
  draftId: string;
  name: string;
  item: ChangeItem;
}

interface MapPlanRowBase {
  key: string;
  state: MapPlanRowState;
  blockedBy: MapPlanBlock | null;
  error: MapPlanRowError | null;
  result: MapPlanRowResult | null;
  /** MPR-FR-TVOR. */
  progress?: MapPlanRowProgress | null;
}

/** MPR-FR-TQVZ: one row of a proposal. */
export type MapPlanRow =
  | (MapPlanRowBase & { kind: "create_issue"; fields: CreateIssueFields })
  | (MapPlanRowBase & { kind: "modify_issue"; fields: ModifyIssueFields })
  | (MapPlanRowBase & { kind: "create_milestone"; fields: CreateMilestoneFields })
  | (MapPlanRowBase & { kind: "modify_milestone"; fields: ModifyMilestoneFields })
  | (MapPlanRowBase & { kind: "new_draft"; fields: NewTaskFields })
  | (MapPlanRowBase & { kind: "modify_draft"; fields: ModifyTaskFields })
  | (MapPlanRowBase & { kind: "drop_draft"; fields: DropTaskFields });

/** MPR-FR-TQVZ: one batch of rows that belongs to one comment. */
export interface MapPlanProposal {
  id: string;
  discussionId: string;
  /** MPR-FR-RVRN: the owner of the discussion. Absent for a Map thread. */
  owner?: { target: DiscussionTarget; fragmentFile?: string | null };
  /** MPR-FR-MNTY: the kind of the delivery source at the recording, `none` where no plan was available. */
  source?: "github" | "file" | "none";
  commentId: string;
  createdAt: string;
  /** MPR-FR-QIJF: when Synthesis asked the agent to prepare the failed rows again. */
  reprepareRequestedAt?: string;
  /** MPR-FR-LDJH: when Synthesis gave the agent its follow-up turn. */
  followUpRequestedAt?: string;
  /** MPR-FR-XWDC: what the author decided before the proposal, in one line. */
  decided?: string;
  /** MPR-FR-XWDC: what the work touches, in one line. */
  touches?: string;
  rows: MapPlanRow[];
}

/** MPR-FR-SGYA: the payload of `"map plan proposals changed"`. */
export interface MapPlanProposalsChangedPayload {
  discussionId: string;
}

/** CMS-FR-OIUO: the attachment of a human comment that sets the focus of a turn. */
export interface MapNodeAttachment {
  kind: "mapNode";
  node: MapNodeRef;
}

/** CMS-FR-OIUO: the reference of an agent comment to one plan proposal. */
export interface MapPlanProposalReference {
  kind: "mapPlanProposal";
  proposalId: string;
  /** CMS-FR-BSQB: present on the comment an update of the proposal appended. */
  update?: ProposalUpdateCounts;
}

/** MPR-FR-EDTS: the edited fields of one row. A field that is present is an edit; `null` removes a value. */
export interface RowEdits {
  title?: string;
  body?: string;
  type?: string | null;
  milestone?: { number: number; title: string } | null;
  parent?: { issue: number } | { row: string } | null;
  /** A new issue: the full list of labels. */
  labels?: string[];
  /** A changed issue: the labels to add and to remove. */
  labelsAdd?: string[];
  labelsRemove?: string[];
  status?: string;
  close?: "none" | "completed" | "not_planned";
  /** A new task. */
  name?: string;
  prompt?: string;
}

/** MPR-FR-CTLG: the lists from which an edit chooses its values. `labels` is null where they cannot be read. */
export interface PlanCatalog {
  milestones: { number: number; title: string; state: "open" | "closed" }[];
  types: string[];
  statuses: string[];
  labels: string[] | null;
  /** The logins that an issue can be assigned to; null where they cannot be read, absent for a Flow file. */
  assignees?: string[] | null;
  /** The plan issues, for the parent picker. */
  issues: { number: number; title: string; parent?: number | null }[];
}
