/**
 * The first change of a file of the code branch on a main branch: where does
 * the edit go (`EDR-edit-redirect.md` EDR-FR-JZVG, EDR-FR-RAFI, EDR-FR-MZNT;
 * `MBW-main-branch-write.md` MBW-FR-NKWT).
 *
 * The choice dialog comes before the confirmation of the main branch write.
 * A stream choice reaches the shell through the applier, which opens the file
 * from the stream. A direct write leads to the confirmation, and after it the
 * choice is recorded.
 */
import { logInfo, logWarn } from "../../logging";
import { chooseEditRedirect, clearEditRedirectChoice, editRedirectSnapshot } from "../editRedirect";
import { requestEditRedirectChoice } from "../editRedirectRequests";
import { showToast } from "../toasts";
import { pathOfDocKey } from "../streamDocKey";
import type { BranchWriteGuard, EditRedirect } from "../../types";
import { needsConfirmation } from "./flow";
import { guardReads } from "./reads";
import { requestMainBranchWrite } from "./requests";

/** The file that the editing surface of the gate shows (`primeEditGate`). */
export interface EditTarget {
  /** The key of the document in its edit session store. */
  key: string;
  /** Whether a change of this file may be redirected (EDR-FR-WXQE). */
  redirectable: boolean;
  /** Set for a tab that edits the working copy of a stream. */
  streamId?: string;
}

/** What the shell does for a stream choice: open the file from that stream. */
export type RedirectApplier = (redirect: EditRedirect, key: string, branch: string | null) => void;

let applier: RedirectApplier | null = null;

export function setRedirectApplier(next: RedirectApplier | null): void {
  applier = next;
}

export function applyRedirect(redirect: EditRedirect, key: string, branch: string | null): void {
  if (!applier) {
    logWarn(["frontend"], "edit redirect has no surface to apply it", {});
    return;
  }
  applier(redirect, key, branch);
}

/** EDR-FR-JZVG: whether the next change of `target` waits for a choice or a stream. */
export function redirectWanted(target: EditTarget | null, guard: BranchWriteGuard | null): boolean {
  if (!target?.redirectable || target.streamId) return false;
  if (!guard?.isMain) return false;
  return editRedirectSnapshot().redirect?.kind !== "direct";
}

export type RedirectOutcome = "applied" | "direct" | "cancelled";

/**
 * Settle one held change. With a stream choice that holds, the file opens from
 * that stream and no dialog shows (EDR-FR-RAFI). With no choice, the dialog
 * shows.
 */
export async function settleRedirect(
  target: EditTarget,
  guard: BranchWriteGuard,
): Promise<RedirectOutcome> {
  const held = editRedirectSnapshot();
  if (held.redirect?.kind === "stream" && !held.removed.has(held.redirect.streamId)) {
    logInfo(["frontend"], "edit follows the stream of the choice", {
      streamId: held.redirect.streamId,
    });
    applyRedirect(held.redirect, target.key, guard.branch);
    return "applied";
  }
  const fileName = pathOfDocKey(target.key).split("/").pop() ?? "";
  logInfo(["frontend"], "edit redirect dialog shown", { branch: guard.branch });
  const answer = await requestEditRedirectChoice({ branch: guard.branch, fileName });
  if (answer === null) {
    logInfo(["frontend"], "edit redirect dialog cancelled", {});
    return "cancelled";
  }
  if (answer.kind === "stream") {
    applyRedirect(answer.redirect, target.key, guard.branch);
    return "applied";
  }
  // EDR-FR-MZNT: the choice to write the branch leads to the confirmation.
  if (needsConfirmation(guard)) {
    const confirmed = await requestMainBranchWrite({
      write: "edit_file",
      branch: guard.branch,
      guard,
      readError: null,
    });
    if (!confirmed) return "cancelled";
  }
  try {
    await chooseEditRedirect({ kind: "direct" });
  } catch (e) {
    logWarn(["frontend"], "edit redirect direct choice not recorded", { error: String(e) });
    showToast({
      key: "edit-redirect-direct",
      level: "Error",
      title: "The choice was not recorded",
      body: "The write to the branch is confirmed. The application asks again at the next change.",
      address: null,
    });
  }
  return "direct";
}

/**
 * EDR-FR-OQTG: **Change where edits go** on a redirected tab. It clears the
 * choice and opens the dialog again. A new choice replaces the earlier one.
 * A direct write brings the tab back to the file of the branch.
 */
export async function changeWhereEditsGo(key: string): Promise<void> {
  const fail = (body: string) =>
    showToast({ key: "edit-redirect-change", level: "Error", title: "The choice was not changed", body, address: null });
  let guard: BranchWriteGuard;
  try {
    guard = await guardReads().read(null, false);
  } catch (e) {
    logWarn(["frontend"], "edit redirect could not read the branch", { error: String(e) });
    fail("The branch could not be read. The edits of the tab go where they went before.");
    return;
  }
  try {
    await clearEditRedirectChoice();
  } catch (e) {
    logWarn(["frontend"], "edit redirect could not be cleared", { error: String(e) });
    fail("The choice could not be cleared. The edits of the tab go where they went before.");
    return;
  }
  const outcome = await settleRedirect({ key, redirectable: true }, guard);
  if (outcome === "direct") applyRedirect({ kind: "direct" }, key, guard.branch);
}
