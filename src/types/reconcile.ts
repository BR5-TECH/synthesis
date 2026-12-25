/**
 * The shapes of Reconcile (`specifications/core/RCN-reconcile.md`) and of the
 * publish of a proof of delivery (`POD-proof-of-delivery.md`). Field names are
 * camelCase, as the backend serializes them.
 */

/** RCN contract surface: the kind of a finding. */
export type ReconcileFindingKind = "hld_hunk" | "off_hld" | "changed_since_planned";

/** RCN contract surface: one answer of the decision ledger. */
export interface ReconcileAnswer {
  question: string;
  answer: string;
  pass: number;
}

/** RCN contract surface: `Finding`. */
export interface ReconcileFinding {
  id: string;
  kind: ReconcileFindingKind;
  featureId: string | null;
  /** The merged plan items that the finding rests on. */
  itemIds: string[];
  evidence: {
    commits: string[];
    runId: string | null;
    /** Whether the run has a stored proof of delivery. */
    hasProof: boolean;
    answers: ReconcileAnswer[];
  };
  /** `hld_hunk` alone. */
  proposalRef: { proposalId: string; path: string } | null;
  /** RFC 3339 UTC: the latest merge that the finding rests on. */
  mergedAt: string;
}

/** RCN contract surface: the answer of `"list reconcile findings"`. */
export interface ReconcileFindings {
  findings: ReconcileFinding[];
  /** RCN-FR-OKWL: the count of the items in sync of the last pass. */
  inSync: number;
}

/** RCN-FR-YMXX: the payload of `"reconcile findings changed"`. */
export interface ReconcileFindingsChangedPayload {
  open: number;
  running: boolean;
}

/** RCN contract surface: the answer of `"start reconcile"`. */
export interface ReconcileStart {
  started: boolean;
}

/** POD contract surface: the answer of `"publish proof (run_id)"`. */
export interface PublishedProof {
  url: string;
}
