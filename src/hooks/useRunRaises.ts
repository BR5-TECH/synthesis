/**
 * The notifications of runs (`../../specifications/ui/GRU-graduation-runs.md`
 * GRU-FR-BLSS, `../../specifications/ui/NTF-notifications.md` NTF-FR-KSAW,
 * NTF-FR-MERG).
 *
 * Subscribed at the shell, because a run is unattended by design: a listener
 * scoped to the Runs panel would hear nothing for exactly the runs the author
 * most needs telling about. Keyed by the run, so a run raising twice replaces
 * its own notification rather than stacking a second beside it (NTF-FR-07), and
 * addressed to the run so activating it lands on the section with that run
 * selected.
 *
 * Progress raises nothing: a run that is merely still working is not news
 * (NTF-FR-24), which `raisesForRun` is the whole of.
 */

import { useEffect, useRef, type MutableRefObject } from "react";

import * as api from "../api";
import { onGraduationRunChanged } from "../events";
import { logDebug } from "../logging";
import {
  mergedPullRequest,
  raiseEntry,
  raiseKey,
  raiseLevel,
  raiseStatement,
  raiseTitle,
  raisesForRun,
  seedRaisedEntries,
  shownInOpenPullRequestWindow,
  stateLabelOf,
} from "../state/graduation";
import { mintAddress } from "../state/notificationAddress";
import type { raiseNotification } from "../state/notifications";
import { useResyncEpoch } from "../state/resync";

type Raise = Parameters<typeof raiseNotification>[0];

export function useRunRaises({
  projectKey,
  worktree,
  rootRef,
  bumpDrafts,
  raise,
}: {
  projectKey: string | null;
  worktree: string | null;
  /** Read at delivery time, so the subscription is made once. */
  rootRef: MutableRefObject<{ projectKey: string | null; worktree: string | null }>;
  /** DRP-FR-35: every surface showing a draft's lock reads it again. */
  bumpDrafts: () => void;
  /** NTF-FR-24: the shell's one caller of the notification facility. */
  raise: (raise: Raise) => void;
}) {
  // GRU-FR-BLSS: the runs that already rest when a project opens count as raised.
  const raisedEntriesRef = useRef(new Map<string, string>());
  /** NTF-FR-MERG: the runs of one pull request raise once. */
  const mergedRef = useRef(new Set<number>());
  const resync = useResyncEpoch();
  useEffect(() => {
    mergedRef.current = new Set();
    if (!projectKey || !worktree) return;
    void api.listGraduationQueue().then(
      (queue) => {
        const runs = Array.isArray(queue?.runs) ? queue.runs : [];
        const seeded = seedRaisedEntries(raisedEntriesRef.current, runs);
        for (const run of runs) {
          const merged = mergedPullRequest(run);
          if (merged !== null) mergedRef.current.add(merged);
        }
        logDebug(["frontend"], "the resting runs of the project count as raised", { seeded });
      },
      () => {},
    );
    // RNU-FR-AWAY: the summary of a return names what ended in the meantime, so
    // the runs that rest then count as raised.
  }, [projectKey, worktree, resync]);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    // GRU-FR-BLSS: the entry each run last raised for, so a change of a run
    // that stays in the same rest raises nothing again.
    const raisedEntries = raisedEntriesRef.current;
    void onGraduationRunChanged((payload) => {
      // DRP-FR-35 / NAW-FR-44: every surface showing a draft's lock re-reads it
      // on the same signal, so the panel and any open tab follow the run.
      bumpDrafts();
      const { projectKey: key, worktree: tree } = rootRef.current;
      if (!key || !tree) return;
      void api
        .getGraduationRun(payload.runId)
        .then((run) => {
          // GRU-FR-BLSS: `interrupted` is the one state the run itself has to be
          // read to decide — a stop the author caused is not news to them.
          if (!raisesForRun(run)) {
            // The run left the state it raised for, so its next entry raises.
            if (raisedEntries.delete(run.id)) {
              logDebug(["frontend"], "a run left the state it raised for", {
                runId: run.id,
                state: run.state,
              });
            }
            return;
          }
          if (shownInOpenPullRequestWindow(run)) return;
          const entry = raiseEntry(run);
          if (raisedEntries.get(run.id) === entry) {
            logDebug(["frontend"], "a run changed in the state it raised for", {
              runId: run.id,
              state: run.state,
            });
            return;
          }
          raisedEntries.set(run.id, entry);
          const merged = mergedPullRequest(run);
          if (merged !== null) {
            if (mergedRef.current.has(merged)) return;
            mergedRef.current.add(merged);
          }
          raise({
            key: raiseKey(run),
            // GRU-FR-BLSS: Warn, Info, or Error by the state the run rests in.
            level: raiseLevel(run),
            title: raiseTitle(run, stateLabelOf(run)),
            body: raiseStatement(run),
            address: mintAddress(key, tree, {
              kind: "run",
              runId: run.id,
            }),
          });
        })
        // A run that has gone between the event and the read has nothing to
        // call anyone back to.
        .catch(() => {});
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
    // The subscription is made once; the refs are read at delivery time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}
