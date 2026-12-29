/**
 * The shapes of a Go (`FOR-factory-orchestrator.md` FOR-FR-UBZD to
 * FOR-FR-RJSG).
 */
import type { FactoryLevel, FactoryState, MergeRule, PackageKind } from "./factory";
import type { RowEdits } from "./mapPlan";

/** FOR-FR-UBZD: what a Go covers. */
export type GoScope =
  | {
      kind: "package";
      discussionId: string;
      proposalId: string;
      /** The row of the feature. */
      rowKey: string;
      edits?: { rowKey: string; edits: RowEdits }[];
    }
  | { kind: "feature"; itemId: string }
  | { kind: "milestone"; itemId: string }
  | { kind: "release"; name: string }
  | { kind: "items"; itemIds: string[] };

/** FOR-FR-LPUN: an item id, a task id, or the row key of a package, as the author saw it. */
export interface GoSeen {
  id: string;
  fingerprint: string;
}

/** FOR-FR-URID: a task that the Go adds to the plan. */
export interface GoCreates {
  id: string;
  taskId: string | null;
  name: string;
  featureId: string;
  after: string[];
}

export interface GoWait {
  id: string;
  /** `id` is null outside the plan. */
  on: { kind: "item" | "external" | "author"; id: string | null; label: string }[];
}

export type GoLeftOutReason = "shelved" | "no_text" | "delivered_outside" | "finished";

/** FOR contract surface: `GoPreview`. */
export interface GoPreview {
  /** MPR-FR-SDHR: what a package makes. Null for another scope, and absent from an older backend. */
  makes?: PackageKind | null;
  /** BTD-FR-UKLN: the ticket that a package takes into the plan. */
  ticket?: number | null;
  scope: GoScope;
  planRevision: string;
  seen: GoSeen[];
  approves: string[];
  creates: GoCreates[];
  startsNow: string[];
  waits: GoWait[];
  leftOut: { id: string; reason: GoLeftOutReason }[];
  overlaps: { items: [string, string]; paths: string[] }[];
  mergeRule: MergeRule;
  levelBefore: FactoryLevel;
}

export type GoStep = "package" | "tasks" | "holds" | "merge_rule" | "approvals" | "level";

/** FOR contract surface: `GoAnswer`. */
export interface GoAnswer {
  complete: boolean;
  step: GoStep | null;
  error: { code: string; message: string; id: string | null } | null;
  /** FOR-FR-AXWL: the first status that GitHub did not take. */
  statusError: { code: string; message: string } | null;
  state: FactoryState;
}
