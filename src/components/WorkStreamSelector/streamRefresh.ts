/**
 * The **Refresh** button of the dropdown
 * (`../../../specifications/ui/WSS-work-stream-selector.md` WSS-FR-ZTQB,
 * WSS-FR-HNYC).
 *
 * The backend reads the pull request of every stream on GitHub and removes each
 * stream whose pull request merged. The listing and the open pull requests are
 * then read again.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { errorLogCode } from "../../errorLogCode";
import { logInfo, logWarn } from "../../logging";
import { refreshOpenPullRequests } from "../../state/openPullRequests";

const FAILED = "The streams could not be refreshed from GitHub.";

/** WSS-FR-HNYC: what the line says when `unread` states could not be read. */
function unreadText(unread: number): string | null {
  if (unread === 0) return null;
  return unread === 1
    ? "The state of 1 pull request could not be read from GitHub."
    : `The state of ${unread} pull requests could not be read from GitHub.`;
}

export function useStreamRefresh(open: boolean, reload: () => void) {
  const [refreshing, setRefreshing] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  /** The gate: a second activation can come before the state renders. */
  const running = useRef(false);
  const mounted = useRef(true);
  /** The listing read of now, not of the moment the refresh started. */
  const reloadRef = useRef(reload);
  reloadRef.current = reload;
  const openRef = useRef(open);
  openRef.current = open;

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  // WSS-FR-HNYC: the close of the dropdown clears the line.
  useEffect(() => {
    if (!open) setProblem(null);
  }, [open]);

  const refresh = useCallback(() => {
    if (running.current) return;
    running.current = true;
    setRefreshing(true);
    setProblem(null);
    const settle = (text: string | null) => {
      running.current = false;
      if (!mounted.current) return;
      setRefreshing(false);
      if (openRef.current) setProblem(text);
      reloadRef.current();
      void refreshOpenPullRequests(true);
    };
    api
      .refreshStreamPullRequests()
      .then(({ unread }) => {
        logInfo(["frontend", "remote"], "work streams refreshed from GitHub", { unread });
        settle(unreadText(unread));
      })
      .catch((reason: unknown) => {
        // The typed code alone: the text of a refusal can hold a path.
        logWarn(["frontend", "remote"], "work streams could not be refreshed", {
          code: errorLogCode(reason),
        });
        settle(FAILED);
      });
  }, []);

  return { refreshing, problem, refresh };
}
