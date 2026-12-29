/** The way to the drift review from the other surfaces (`DRV-drift-review.md` DRV-FR-EFCV). */
import { requestDashboardThing } from "./dashboardRequests";
import { askDriftFocus } from "./driftChecks";

/** Show the differences of one check beside the conversation. */
export function showDrift(checkId: string): void {
  askDriftFocus(checkId);
  requestDashboardThing({ kind: "drift", checkId });
}
