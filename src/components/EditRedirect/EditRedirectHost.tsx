/**
 * Where the shell mounts the choice dialog of the edit redirect (EDR-FR-BNWF,
 * SNV-FR-56). It follows the request store and mounts one dialog per request.
 */
import { useSyncExternalStore } from "react";

import {
  currentEditRedirectRequest,
  subscribeEditRedirectRequest,
} from "../../state/editRedirectRequests";
import { EditRedirectDialog } from "./EditRedirectDialog";

export function EditRedirectHost() {
  const request = useSyncExternalStore(subscribeEditRedirectRequest, currentEditRedirectRequest);
  if (!request) return null;
  return <EditRedirectDialog key={request.id} request={request} />;
}
