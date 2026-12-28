/**
 * CFP-FR-OJZC: the conflict panel in its tab. **Discuss** shows the panel beside the
 * conversation, because the tab has none.
 */
import { requestDashboardAttention } from "../../state/dashboardRequests";
import { conflictOpener, showConflicts } from "../../state/conflictRoutes";
import { ConflictsTab } from "./ConflictPanel";
import { useConflictAgent } from "./useConflictAgent";

export function ConflictsHere() {
  const agent = useConflictAgent();
  return (
    <ConflictsTab
      agent={agent}
      openerOf={conflictOpener}
      onDiscuss={() => {
        showConflicts();
        requestDashboardAttention(false);
      }}
    />
  );
}
