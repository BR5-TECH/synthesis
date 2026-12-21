/**
 * The toasts of the actions of the Factory region (`FRG-factory-region.md`
 * FRG-FR-QOFK, `NTF-notifications.md` NTF-FR-TSRL): an Info toast for a
 * success, an Error toast for a refusal.
 */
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
