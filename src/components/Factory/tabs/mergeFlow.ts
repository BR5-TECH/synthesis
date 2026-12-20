/**
 * The write path of the merge decision tab (`MGD-merge-decision.md`
 * MGD-FR-EZCM, MGD-FR-ANGW, MGD-FR-MSOM; `MBW-main-branch-write.md`
 * MBW-FR-JVRV, MBW-FR-UWLE).
 *
 * Before the merge, the guard of each main branch that the merge is known to
 * write is read, and each branch with no confirmation asks the author, one
 * after the other. A cancel at any of them writes nothing in any repository.
 * Then the merge is invoked once. The backend checks every branch of the merge
 * before its first write (GSM-FR-CVLN), so a branch the surface did not know
 * comes back as a refusal that carries its guard, asks the author, and the
 * merge is invoked again.
 */
import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import {
  ERR_UNCONFIRMED,
  guardReads,
  needsConfirmation,
  requestMainBranchWrite,
  runMainBranchWrite,
  WRITE_CANCELLED,
  type WriteCancelled,
} from "../../../state/mainBranchWrite";
import type {
  BranchWriteGuard,
  FactoryError,
  MergeOutcome,
  MergePublication,
  MergeWrite,
  PublishedProof,
} from "../../../types";

/** One main branch that a merge writes. `repository` names a submodule; it is absent for the main one. */
export interface WriteTarget {
  branch: string;
  repository?: string;
}

/**
 * The refusal `main_branch_write_unconfirmed` of a Factory operation, in the
 * text form that the main branch write flow reads (MBW-FR-YSMC). `refusal` is
 * the typed refusal of the backend, so the caller reads its `writes` again
 * where the flow passes the refusal on.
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

/** FOR-FR-CIIC: the `writes` that a merge refusal carries, or null. */
export function refusalWrites(error: unknown): MergeWrite[] | null {
  const writes = (originalRefusal(error) as { writes?: unknown } | null)?.writes;
  return Array.isArray(writes) ? (writes as MergeWrite[]) : null;
}

/** MBW-FR-JVRV / MBW-FR-UWLE: ask for each branch in order. False where the author cancels one. */
export async function confirmEachWrite(targets: readonly WriteTarget[]): Promise<boolean> {
  for (const target of targets) {
    let guard: BranchWriteGuard;
    try {
      guard = await guardReads().read(target.branch, false, target.repository);
    } catch (e) {
      // MBW-FR-UNAN: a failed read shows the confirmation with the error.
      logWarn(["frontend"], "branch write guard read failed", { write: "merge_factory_task" });
      const ok = await requestMainBranchWrite({
        write: "merge_factory_task",
        branch: target.branch,
        guard: null,
        readError: String(e),
      });
      if (!ok) return false;
      continue;
    }
    if (!needsConfirmation(guard)) continue;
    const ok = await requestMainBranchWrite({ write: "merge_factory_task", branch: target.branch, guard, readError: null });
    if (!ok) return false;
  }
  return true;
}

/** MGD-FR-EZCM / MGD-FR-ANGW: merge one task after each write is confirmed. */
export async function mergeWithConfirmations(
  itemId: string,
  publication: MergePublication,
  targets: readonly WriteTarget[],
  onWrites: (writes: MergeWrite[]) => void = () => {},
): Promise<MergeOutcome | WriteCancelled> {
  if (!(await confirmEachWrite(targets))) {
    logInfo(["frontend"], "factory task merge cancelled", { itemId, outcome: "cancelled" });
    return WRITE_CANCELLED;
  }
  const invoke = () =>
    api.mergeFactoryTask(itemId, publication).catch((e: unknown) => {
      // MGD-FR-XSUG: a refusal names the writes of the merge, also while it asks for a confirmation.
      const writes = refusalWrites(e);
      if (writes) onWrites(writes);
      return Promise.reject(asWriteRefusal(e));
    });
  try {
    return await runMainBranchWrite("merge_factory_task", invoke, { branch: targets[0]?.branch ?? null, ensured: true });
  } catch (e) {
    // MBW-FR-YSMC: a second refusal ends the write with the typed refusal of the backend.
    throw originalRefusal(e);
  }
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
