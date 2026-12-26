/**
 * DSH-FR-IIZX, DSH-FR-EWBC: each request to the Dashboard conversation opens
 * the Dashboard, whichever surface asked. The Dashboard then takes the request
 * from `../../state/dashboardRequests`.
 */
import { useEffect, useRef } from "react";

import { subscribeDashboardRequests } from "../../state/dashboardRequests";

export function useDashboardRoute(goHome: () => void): void {
  // The shell makes the route anew on each render.
  const route = useRef(goHome);
  route.current = goHome;
  useEffect(() => subscribeDashboardRequests(() => route.current()), []);
}
