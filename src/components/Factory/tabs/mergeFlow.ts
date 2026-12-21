/**
 * The write path of the merge decision tab (`MGD-merge-decision.md`
 * MGD-FR-MSOM; `MBW-main-branch-write.md`). The tab merges nothing: the pull
 * request merges on GitHub (MGD intent). The one write to a main branch is the
 * publication of a proof, after the confirmation of the write guard.
 */
import * as api from "../../../api";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { ERR_UNCONFIRMED, runMainBranchWrite, type WriteCancelled } from "../../../state/mainBranchWrite";
import type { FactoryError, PublishedProof } from "../../../types";

/**
 * The refusal `main_branch_write_unconfirmed` of a Factory operation, in the
 * text form that the main branch write flow reads (MBW-FR-YSMC). `refusal` is
 * the typed refusal of the backend.
 */
export class FactoryWriteRefusal extends Error {
  readonly refusal: FactoryError;
  constructor(refusal: FactoryError) {
    const guard = refusal.guard ?? null;
    super(guard ? `${ERR_UNCONFIRMED}: ${JSON.stringify(guard)}` : ERR_UNCONFIRMED);
    this.refusal = refusal;
  }
}

/**
 * FOR-FR-UXLQ: the refusal of a Factory operation is a typed object, and the
 * refusal `main_branch_write_unconfirmed` carries the guard of the branch that
 * needs the confirmation in its `guard` field. The main branch write flow reads
 * a refusal as text, so that refusal is given to it as text with its guard.
 * Each other refusal stays as it is.
 */
export function asWriteRefusal(error: unknown): unknown {
  if (factoryErrorCode(error) !== ERR_UNCONFIRMED || typeof error !== "object" || error === null) return error;
  return new FactoryWriteRefusal(error as FactoryError);
}

/** The typed refusal of the backend behind a refusal that the flow passed on. */
export function originalRefusal(error: unknown): unknown {
  return error instanceof FactoryWriteRefusal ? error.refusal : error;
}

/**
 * MGD-FR-MSOM: publish the proof. The surface does not know the Pages branch,
 * so the refusal of the backend carries its guard and asks the author
 * (MBW-FR-YSMC).
 */
export function publishWithConfirmation(runId: string): Promise<PublishedProof | WriteCancelled> {
  const invoke = () => api.publishProof(runId).catch((e: unknown) => Promise.reject(asWriteRefusal(e)));
  return runMainBranchWrite("publish_proof", invoke, { ensured: true }).catch((e: unknown) =>
    Promise.reject(originalRefusal(e)),
  );
}
