/**
 * The toasts of the actions of the Factory region (`FRG-factory-region.md`
 * FRG-FR-QOFK, `NTF-notifications.md` NTF-FR-TSRL): an Info toast for a
 * success, an Error toast for a refusal.
 */
import { logWarn } from "../logging";
import type { ApprovalAnswer } from "../types/factory";
import { factoryErrorMessage } from "./factoryErrors";
import { showToast } from "./toasts";

/** The key of a Factory action toast. A later action replaces the toast of an earlier one. */
export const FACTORY_ACTION_KEY = "factory-action";

/** An Info toast for an action that succeeded. */
export function showFactoryDone(title: string, body = ""): void {
  showToast({ key: FACTORY_ACTION_KEY, level: "Info", title, body, address: null }, { priority: true });
}

/** An Error toast that names why the core refused an action. */
export function showFactoryRefusal(title: string, reason: unknown): void {
  showToast(
    {
      key: FACTORY_ACTION_KEY,
      level: "Error",
      title,
      body: factoryErrorMessage(reason),
      address: null,
    },
    { priority: true },
  );
}

/**
 * RMP-FR-MLJB / CRA-FR-GJSP: the approval or the revoke is made, and GitHub did
 * not take the status. `retry` makes the same operation again.
 */
export function showStatusNotSet(answer: ApprovalAnswer, retry: () => void): boolean {
  const { statusError } = answer;
  if (!statusError) return false;
  logWarn(["frontend", "remote"], "factory status not set on GitHub", { code: statusError.code });
  showToast(
    {
      key: FACTORY_ACTION_KEY,
      level: "Error",
      title: answer.approval === "approved" ? "Approved, but not Ready on GitHub" : "Revoked, but still Ready on GitHub",
      body: factoryErrorMessage(statusError),
      address: null,
      link: { label: "Retry", onActivate: retry },
    },
    { priority: true },
  );
  return true;
}
