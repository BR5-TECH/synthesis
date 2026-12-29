/**
 * The agent notes and the follow-ups of a run
 * (`../../specifications/core/RNF-run-notes-and-follow-ups.md`).
 */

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
  /** RNF-FR-YTJE: the task that the author made from the note. */
  draftId?: string | null;
  /** RNF-FR-VCXB: the feature that the task belongs to. */
  changeRequestFeatureId?: string | null;
}

/** RNF contract surface: the kind of a follow-up. */
export type FollowUpKind = "task" | "defect";

/** RNF-FR-DWOT: the states of a follow-up. */
export type FollowUpState = "proposed" | "accepted" | "dismissed";

/** RNF contract surface: `FollowUpDecision`. */
export type FollowUpDecision = "go" | "plan" | "accept" | "dismiss";

/** RNF contract surface: `FollowUp`, one follow-up a run agent proposes (RNF-FR-MJFJ). */
export interface FollowUp {
  /** RNF-FR-HNES: `f1`, `f2`, … */
  id: string;
  kind: FollowUpKind;
  title: string;
  /** PFU-FR-TZKA: the task text, as Markdown. */
  description: string;
  /** RNF-FR-KEUO: how many times an agent changed the text. */
  revision?: number;
  reason: string;
  turnKind: string;
  pass: number;
  /** RFC 3339 UTC. */
  at: string;
  state: FollowUpState;
  decidedAt?: string | null;
  /** RNF-FR-OBWT: the task that the accept created. */
  draftId?: string | null;
  /** RNF-FR-GWOJ: the feature that the task belongs to. */
  changeRequestFeatureId?: string | null;
}
