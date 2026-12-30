// Drift checks (`DRF-drift-checks.md` contract surface).
import type { BranchWriteGuard } from "./mainBranchWrite";

/**
 * DRF-FR-HOOL: what a check compares. `design` is the HLD and the features with the
 * specifications, and `built` is the HLD and the specifications with the code and the tests.
 */
export type DriftArea = "design" | "built";

/** DRF-FR-XTBT: what a difference needs from the author. */
export type DriftKind = "old_text" | "missing_work" | "missing_test" | "your_call" | "small";

export type DriftCheckState = "waiting" | "running" | "ended" | "failed" | "stopped";

export type DriftLevel = "hld" | "feature" | "specification" | "code" | "test";

/** Why a check ended. */
export type DriftEndReason = "all_checked" | "page_full" | "time_limit" | "turn_end";

/**
 * DRF-FR-OOVH: what one level says. A level that says nothing has no path and no quote.
 * A `feature` has no path: its `ref` is the plan item.
 */
export interface DriftSide {
  level: DriftLevel;
  path: string | null;
  line: number | null;
  ref: string | null;
  quote: string | null;
}

/** DRF-FR-YBXV: one edit of an HLD file. An empty `old` adds `new` after `heading`. */
export interface HldEdit {
  path: string;
  heading: string | null;
  old: string;
  new: string;
}

/** Why the author can believe that missing work is done or planned. */
export type DriftGap = "closed" | "no_task";

/** One behavior that no test proves. With no path, its `ref` is a plan item. */
export interface DriftBehavior {
  text: string;
  ref: string | null;
  path: string | null;
  quote: string | null;
}

/** DRF-FR-LZMS: one of the two answers, with what follows from it. */
export interface DriftAnswer {
  label: string;
  consequence: string;
  edits: HldEdit[];
  /** A text for new work. */
  work: string | null;
}

export type DriftAnswerKey = "design" | "built";
/** DRF-FR-OKNP: what the author answers. */
export type DriftDecision = DriftAnswerKey | "keep" | "later";

export interface DriftDifference {
  id: string;
  kind: DriftKind;
  question: string;
  statement: string;
  /** On a promise that is not built: its feature is closed, or no open task holds it. */
  gap: DriftGap | null;
  /** On a missing test alone. */
  behaviors: DriftBehavior[];
  featureIds: string[];
  sides: DriftSide[];
  /** DRF-FR-KUOZ: the decision that explains an old text. */
  decision: { name: string; commit: string; at: string } | null;
  answers: Record<DriftAnswerKey, DriftAnswer>;
  recommended: { answer: DriftAnswerKey; reason: string } | null;
  state: "open" | "decided" | "to_plan" | "planned" | "kept";
  answer: DriftDecision | null;
  reason: string | null;
  decidedAt: string | null;
  /** The default agent writes the text of this difference again. */
  rewriting: boolean;
  /** DRF-FR-ODFD: a hash of what the author saw. It goes back with the answer. */
  basis: string;
}

export interface DriftPart {
  title: string;
  featureIds: string[];
  specifications: string[];
  codePaths: string[];
  state: "waiting" | "checked" | "partly_checked" | "not_checked";
  /** The code of the failure of a part that is `not_checked`. */
  cause: string | null;
  dropped: number;
  notChecked: { what: string; why: string }[];
}

export interface DriftCheckSummary {
  id: string;
  area: DriftArea;
  request: string;
  cause: "author" | "agent";
  /** The earlier check that this one continues. */
  continues: string | null;
  /** Null for a check of the area `design`: the default agent does it in its own turn. */
  runId: string | null;
  state: DriftCheckState;
  end: DriftEndReason | null;
  parts: { total: number; checked: number; left: number };
  open: { oldText: number; missingWork: number; missingTest: number; yourCall: number; small: number };
  toPlan: number;
  /** The promises that open tasks hold, so they are no difference. */
  planned: number;
  /** The differences of earlier checks that this one found again and that are still open. */
  knownOpen: number;
  /** The newest check that holds one of them. */
  knownIn: string | null;
  startedAt: string | null;
  endedAt: string | null;
}

export interface DriftCheck {
  summary: DriftCheckSummary;
  commit: string | null;
  parts: DriftPart[];
  differences: DriftDifference[];
}

export interface DriftChecks {
  checks: DriftCheckSummary[];
  specifications: { path: string; state: "never" | "changed" | "unchanged" }[];
}

export interface DriftAnswerInput {
  id: string;
  answer: DriftDecision;
  basis: string;
  reason?: string;
}

export interface DriftError {
  code: string;
  message: string;
  /** On `text_changed` alone: another answer of this check changed the text, or something else did. */
  by?: "answer" | "other";
  /** MBW-FR-YSMC: on `main_branch_write_unconfirmed` alone. */
  guard?: BranchWriteGuard;
}

/** One entry of the answer of `decide_drift` and of `undo_drift`. */
export interface DriftOutcome {
  id: string;
  result: "applied" | "refused";
  error: DriftError | null;
}

/** DRF-FR-VBVF. */
export interface DriftChangedPayload {
  checkId: string;
  running: boolean;
  open: number;
}

/** CMS-FR-DRQX: a drift check that an agent started. */
export interface DriftCheckReference {
  kind: "driftCheck";
  checkId: string;
  /** Cut to 200 characters. */
  request: string;
}
