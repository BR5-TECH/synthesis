/**
 * Where the shell mounts the choice dialog of the edit redirect (EDR-FR-BNWF,
 * SNV-FR-56). It follows the request store and mounts one dialog per request.
 */
import { useSyncExternalStore } from "react";

import {
  currentEditRedirectRequest,
  subscribeEditRedirectRequest,
} from "../../state/editRedirectRequests";
import { DestinationDialog } from "./DestinationDialog";
import { EditRedirectDialog } from "./EditRedirectDialog";

export function EditRedirectHost() {
  const open = useSyncExternalStore(subscribeEditRedirectRequest, currentEditRedirectRequest);
  if (!open) return null;
  if (open.form === "proposal") return <DestinationDialog key={open.request.id} request={open.request} />;
  return <EditRedirectDialog key={open.request.id} request={open.request} />;
}
