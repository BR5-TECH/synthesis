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
import type { BranchWriteGuard, MergeOutcome, MergePublication, PublishedProof } from "../../../types";

/** One main branch that a merge writes. `repository` names a submodule; it is absent for the main one. */
export interface WriteTarget {
  branch: string;
  repository?: string;
}

/**
 * The refusal of a Factory operation is a typed object. The main branch write
 * flow reads the refusal as text, so an object with the code
 * `main_branch_write_unconfirmed` is given to it as that text.
 */
export function asWriteRefusal(error: unknown): unknown {
  if (factoryErrorCode(error) !== ERR_UNCONFIRMED) return error;
  const message = (error as { message?: unknown }).message;
  const text = typeof message === "string" && message.startsWith(ERR_UNCONFIRMED) ? message : ERR_UNCONFIRMED;
  return new Error(text);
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
): Promise<MergeOutcome | WriteCancelled> {
  if (!(await confirmEachWrite(targets))) {
    logInfo(["frontend"], "factory task merge cancelled", { itemId, outcome: "cancelled" });
    return WRITE_CANCELLED;
  }
  return runMainBranchWrite(
    "merge_factory_task",
    () => api.mergeFactoryTask(itemId, publication).catch((e: unknown) => Promise.reject(asWriteRefusal(e))),
    { branch: targets[0]?.branch ?? null, ensured: true },
  );
}

/**
 * MGD-FR-MSOM: publish the proof. The surface does not know the Pages branch,
 * so the refusal of the backend carries its guard and asks the author
 * (MBW-FR-YSMC).
 */
export function publishWithConfirmation(runId: string): Promise<PublishedProof | WriteCancelled> {
  return runMainBranchWrite("publish_proof", () => api.publishProof(runId), { ensured: true });
}
