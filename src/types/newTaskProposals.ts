/**
 * The new-task proposals of a decomposition (`DCP-task-change-proposals.md`,
 * "New-task proposals"; `DRS-task-storage.md` DRS-FR-MXQF, DRS-FR-LPCX).
 */

import type { Participant } from "./comments";
import type { TaskRecord } from "./tasks";

/** DCP contract surface: `NewTaskProposalState`. */
export type NewTaskState = "pending" | "accepted" | "rejected" | "withdrawn";

/** DCP contract surface: `NewTaskProposal`. */
export interface NewTaskProposal {
  id: string;
  /** DCP-FR-CKWC: the decomposition this proposal belongs to. */
  setId: string;
  /** The original task. */
  draftId: string;
  name: string;
  position: number;
  total: number;
  agent: Participant;
  rationale: string;
  threadId: string;
  commentId: string;
  state: NewTaskState;
  revision: number;
  createdDraftId?: string | null;
  createdAt: string;
  decidedAt?: string | null;
}

/** DCP contract surface: `NewTaskDecisionOutcome`. */
export interface NewTaskDecisionOutcome {
  proposal: NewTaskProposal;
  createdTask?: TaskRecord | null;
  commentId?: string | null;
  originKind: "draft_discussion" | "draft_comment";
}

/** DCP-FR-ZDSP: the payload of `"new task proposals changed"`. */
export interface NewTaskProposalsChangedPayload {
  taskId: string;
  proposal?: NewTaskProposal | null;
  cause: "recorded" | "updated" | "decided" | "confirmed";
}

/** DRS-FR-MXQF: the place of a task in a decomposition. */
export interface TaskSequence {
  setId: string;
  position: number;
  total: number;
  originalDraftId: string;
  originalName: string;
}

/** DRS-FR-LPCX: the marker of a superseded task. */
export interface SupersededMarker {
  setId: string;
  confirmedAt: string;
  drafts: { id: string; name: string }[];
}

/** CMS-FR-YKGI: a reference to one new-task proposal. */
export interface NewTaskProposalReference {
  kind: "newDraftProposal";
  proposalId: string;
  draftId: string;
  /** Present on the comment an update appended. */
  update?: "change" | "withdraw";
}

/** CMS-FR-KAXQ: the comment is about one new-task proposal. */
export interface NewTaskSubjectReference {
  kind: "newDraftSubject";
  proposalId: string;
  draftId: string;
}

/** DRP-FR-IAWQ: the hover text and accessible name of a sequence badge. */
export const sequenceLabel = (sequence: TaskSequence, originalName: string): string =>
  `Part ${sequence.position} of ${sequence.total} of “${originalName}”`;

/** DRP-FR-NOXB / NAW-FR-MONI: the hover text of a superseded marker. */
export const supersededLabel = (marker: SupersededMarker): string =>
  `Superseded by ${marker.drafts.map((d) => d.name).join(", ")}`;
