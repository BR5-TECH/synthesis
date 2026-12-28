/**
 * CFP-FR-OJZC: the conflict panel in its tab. **Discuss** shows the panel beside the
 * conversation, because the tab has none.
 */
import { conflictOpener } from "../../state/conflictRoutes";
import { requestDashboardConflicts } from "../../state/dashboardRequests";
import { closeFactoryTab } from "../../state/factoryTabs";
import { ConflictsTab } from "./ConflictPanel";
import { useConflictAgent } from "./useConflictAgent";

export function ConflictsHere() {
  const agent = useConflictAgent();
  return (
    <ConflictsTab
      agent={agent}
      openerOf={conflictOpener}
      onDiscuss={() => requestDashboardConflicts(true)}
      onClose={() => closeFactoryTab({ kind: "conflicts" })}
    />
  );
}
