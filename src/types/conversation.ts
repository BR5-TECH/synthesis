/**
 * The Dashboard conversation: its topics (`TPL-conversation-topics.md`), the
 * record of the author's decisions and the timeline
 * (`CTL-conversation-timeline.md`).
 */
import type { Comment, Discussion } from "./comments";
import type { Actor } from "./memory";

/** TPL-FR-FOUI. */
export type TopicState = "open" | "decided" | "no_decision" | "dropped";

/** TPL contract surface: `Topic`. */
export interface Topic {
  id: string;
  title: string;
  state: TopicState;
  discussionId: string;
  /** Where the topic is: null for the Dashboard conversation, else the words of the place. */
  place: string | null;
  startedAt: string;
  lastAt: string;
  firstCommentId: string;
  lastCommentId: string;
  waitsFor: string | null;
  outcome: string | null;
  raised: { at: string; reason: string }[];
}

/** CTL-FR-JIAA. */
export type DecisionKind =
  | "answer"
  | "go"
  | "start"
  | "approve"
  | "merge"
  | "send_back"
  | "restart"
  | "discard"
  | "edits"
  | "plan"
  | "queue"
  | "focus"
  | "follow_up"
  | "limit"
  | "resume"
  | "topic"
  | "drift";

export type AuthorDecisionOutcome = "done" | "refused" | "undone";

export interface DecisionSubject {
  kind: "item" | "run" | "file" | "milestone" | "topic" | "project";
  ref: string | null;
  name: string;
}

/** CTL contract surface: `DecisionEntry`. */
export interface DecisionEntry {
  id: string;
  at: string;
  kind: DecisionKind;
  outcome: AuthorDecisionOutcome;
  subject: DecisionSubject;
  /** CTL-FR-WDIJ: one line, made by the core. */
  words: string;
  /** CTL-FR-YLZL: why the author refused, in their own words. */
  reason?: string | null;
  /** Who decided. An entry of an earlier build has nobody. */
  by?: Actor | null;
  inboxId?: string | null;
  discussionId?: string | null;
  commentId?: string | null;
  topicId?: string | null;
  undoes?: string | null;
  /** CTL-FR-GRPW: the subject that it belongs to. A host of an earlier build gives none. */
  group?: { key: string; title: string };
}

/** CTL-FR-FCTC: where the author decided. The argument `decidedAt` of each decision command. */
export interface DecisionContext {
  discussionId?: string;
  commentId?: string | null;
  inboxId?: string | null;
  /** CTL-FR-YLZL: why the author refuses. Absent where the author gave no reason. */
  reason?: string;
}

/** CTL-FR-YLZL: the place of a decision with the reason of the author, where there is one. */
export const withReason = (at: DecisionContext | undefined, reason: string): DecisionContext | undefined =>
  reason === "" ? at : { ...at, reason };

/** The `decidedAt` argument of a decision command. Absent where the author decided on another surface. */
export const decidedOn = (decidedAt?: DecisionContext): { decidedAt?: DecisionContext } => (decidedAt ? { decidedAt } : {});

/** CTL-FR-WHEW: one subject on one day. A host of an earlier build does not give the optional fields. */
export interface TimelineMark {
  /** The subject, the same on each day. */
  key?: string;
  kind: "decided" | "open" | "talk";
  title: string;
  detail: string;
  /** Its first comment of the day. */
  at: string;
  /** CTL-FR-FJVM: its first comment in the Dashboard conversation. */
  commentId: string | null;
  /** Each of its comments in the Dashboard conversation. */
  commentIds?: string[];
  /** Where it has no comment there: the discussion to open. */
  discussionId?: string | null;
  /** CTL-FR-IXTQ: in order of time. */
  topics?: { id: string; title: string }[];
  /** CTL-FR-ERCZ. */
  decisionCount?: number;
}

export interface TimelineDay {
  /** The local date of the machine, `YYYY-MM-DD`. */
  date: string;
  /** The first comment of the day, or null on a day with talks in other discussions alone. */
  firstCommentId?: string | null;
  marks: TimelineMark[];
}

/** CTL-FR-TXES. `discussion.comments` is empty: `comments` is the page. */
export interface DiscussionPage {
  discussion: Discussion;
  comments: Comment[];
  earlier: number;
  later: number;
}

/** PST-FR-12. */
export interface DueReminder {
  noteId: string;
  /** The first words of the note. */
  text: string;
  entity: string | null;
  at: string;
}

/** FOR-FR-OHEK. */
export interface RunChangeFacts {
  files: number;
  added: number;
  removed: number;
  passes: number;
  checks: { state: "passed" | "failed" | "running" | "unknown"; failed: string[] };
}
