/**
 * The listings the two buttons of a run at rest are judged from
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-PHJK).
 */

import { useEffect, useState } from "react";

import * as api from "../../api";
import {
  onGraduationQueueChanged,
  onWorkStreamsChanged,
  onWorktreeContextChanged,
} from "../../events";
import { errorLogCode } from "../../errorLogCode";
import { logWarn } from "../../logging";
import type { PlaceFacts } from "../../state/graduation";

export function usePlaceFacts(runId: string): PlaceFacts {
  const [streams, setStreams] = useState<PlaceFacts["streams"]>("reading");
  const [worktrees, setWorktrees] = useState<PlaceFacts["worktrees"]>("reading");

  useEffect(() => {
    let live = true;
    let running = false;
    let again = false;
    const failed = (what: string) => (err: unknown) => {
      // The code alone: a refusal's detail can carry project paths.
      logWarn(["frontend"], `${what} read failed for a run's place`, {
        runId,
        code: errorLogCode(err),
      });
      return "failed" as const;
    };
    // One read is in flight at a time. The events that arrive while it runs ask
    // for one more read after it.
    const read = async () => {
      if (running) {
        again = true;
        return;
      }
      running = true;
      do {
        again = false;
        await Promise.all([
          api
            .listWorkStreams()
            .catch(failed("work streams"))
            .then((list) => {
              if (live) setStreams(list);
            }),
          api
            .listWorktreesAndBranches()
            .then((context) => context.worktrees)
            .catch(failed("worktrees"))
            .then((list) => {
              if (live) setWorktrees(list);
            }),
        ]);
      } while (again && live);
      running = false;
    };
    const changed = () => void read();
    changed();
    const subscriptions = [
      onWorkStreamsChanged(changed),
      onWorktreeContextChanged(changed),
      onGraduationQueueChanged(changed),
    ];
    return () => {
      live = false;
      subscriptions.forEach((pending) => void pending.then((unlisten) => unlisten()));
    };
  }, [runId]);

  return { streams, worktrees };
}
