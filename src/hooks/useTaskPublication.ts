/**
 * The New Artifact tab's publication state (`NAW-new-artifact.md` NAW-FR-GKBP
 * … NAW-FR-UDPM, served by `../../specifications/core/GHP-github-publication.md`).
 *
 * One read on mount and one per `"task publication changed"` (NAW-FR-TSQE):
 * the action's enablement, its disabled reason, the standing attempt, and the
 * publication section all come from that single call rather than from separate
 * queries.
 *
 * Every mutation is **single-flight** (NAW-FR-JBHV): one gesture is one attempt
 * however impatiently it is repeated.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  cancelTaskPublicationAttempt,
  cancelTaskPublicationConflict,
  getTaskPublication,
  listPublicationRemotes,
  openPublicationIssue,
  publishTaskToGithub,
  resolveTaskPublicationConflict,
  retryTaskPublication,
  updateTaskOnGithub,
} from "../api";
import { onTaskPublicationChanged } from "../events";
import { logError, logInfo, logWarn } from "../logging";
import { publicationErrorText, updateErrorText } from "../state/publicationChoice";
import { showToast } from "../state/toasts";
import { usePublicationChooser, type PublicationChooserState } from "./usePublicationChooser";
import type {
  TaskPublicationView,
  PublicationChoiceInput,
  PublicationMismatch,
  PublicationOutcome,
  PublicationRecoveryChoice,
  PublicationRemoteResolution,
} from "../types";

/** NTF-FR-RMJT: the key of the toast a failed update shows. */
export const UPDATE_FAILED_KEY = "task-update-failed";
/** NTF-FR-RMJT: the title of that toast. */
export const UPDATE_FAILED_TITLE = "Issue not updated";

/** NAW-FR-AQBE: the closed issue an update waits on. */
export interface ClosedIssuePrompt {
  issueNumber: number;
  issueUrl: string;
  repository: string;
}

/** NAW-FR-EOTB: the issue a recovery choice is being offered over. */
export interface RecoveryPrompt {
  issueNumber: number;
  issueUrl: string;
  marker: string;
  /** What differs from the task and the saved choice (GHP-FR-HRUN). */
  mismatches: PublicationMismatch[];
}

export type { PublicationChooserState } from "./usePublicationChooser";

export interface UseTaskPublicationResult {
  view: TaskPublicationView | null;
  /** NAW-FR-DWKA: the picker's data while it is open, or `null`. */
  remotes: PublicationRemoteResolution | null;
  recovery: RecoveryPrompt | null;
  /** NAW-FR-HNVR: the publication chooser while it is open, or `null`. */
  chooser: PublicationChooserState | null;
  /** NAW-FR-JBHV: a call is in flight, so every affordance is inert. */
  busy: boolean;
  /**
   * NAW-FR-KDMW: a call that REACHES GitHub is in flight, which is the only
   * condition under which a publication is in progress. `busy` is every call,
   * an abandon among them, and an abandon is not a publication.
   */
  publishing: boolean;
  /** NAW-FR-HZSW: the typed error of the last failure, rendered inline. */
  error: string | null;
  /** NAW-FR-AQBE: the closed-issue dialog while it is open, or `null`. */
  closedIssue: ClosedIssuePrompt | null;
  /** NAW-FR-KMLN: update the issue of the current record. */
  update: () => Promise<void>;
  /** NAW-FR-AQBE: **Update closed issue**. */
  confirmClosedUpdate: () => Promise<void>;
  /** NAW-FR-AQBE: **Cancel**, Escape, or the close control; invokes nothing. */
  cancelClosedUpdate: () => void;
  /** NAW-FR-DWKA: begin — enumerate, then publish directly or open the picker. */
  begin: () => Promise<void>;
  closePicker: () => void;
  confirmPicker: (remoteName: string, persist: boolean) => Promise<void>;
  /** NAW-FR-VUCK: dismiss the chooser; invokes nothing. */
  closeChooser: () => void;
  /** NAW-FR-RBTE: publish with the choice the author made. */
  confirmChooser: (choice: PublicationChoiceInput) => Promise<void>;
  retry: () => Promise<void>;
  abandon: () => Promise<void>;
  answerRecovery: (choice: PublicationRecoveryChoice) => Promise<void>;
  cancelRecovery: () => Promise<void>;
  openIssue: (url: string) => void;
}

const EMPTY: UseTaskPublicationResult = {
  view: null,
  remotes: null,
  recovery: null,
  chooser: null,
  busy: false,
  publishing: false,
  error: null,
  closedIssue: null,
  update: async () => {},
  confirmClosedUpdate: async () => {},
  cancelClosedUpdate: () => {},
  begin: async () => {},
  closePicker: () => {},
  confirmPicker: async () => {},
  closeChooser: () => {},
  confirmChooser: async () => {},
  retry: async () => {},
  abandon: async () => {},
  answerRecovery: async () => {},
  cancelRecovery: async () => {},
  openIssue: () => {},
};

export function useTaskPublication(
  taskId: string | null,
): UseTaskPublicationResult {
  const [view, setView] = useState<TaskPublicationView | null>(null);
  const [remotes, setRemotes] = useState<PublicationRemoteResolution | null>(
    null,
  );
  const [recovery, setRecovery] = useState<RecoveryPrompt | null>(null);
  const { chooser, openChooser, closeChooser } = usePublicationChooser(taskId);
  const [busy, setBusy] = useState(false);
  const [publishing, setPublishing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [closedIssue, setClosedIssue] = useState<ClosedIssuePrompt | null>(
    null,
  );
  // NAW-FR-JBHV: the guard is a ref rather than the state above, because two
  // activations in one tick would both read the same stale `busy`.
  const inFlight = useRef(false);

  const reload = useCallback(async () => {
    if (!taskId) return;
    try {
      setView(await getTaskPublication(taskId));
    } catch (e) {
      // A read that fails leaves the previous figures rather than blanking the
      // section; the action simply stays as it was until the next event.
      logError(["frontend"], "task publication could not be read", {
        taskId,
        error: String(e),
      });
    }
  }, [taskId]);

  useEffect(() => {
    if (!taskId) {
      setView(null);
      return;
    }
    void reload();
  }, [taskId, reload]);

  // NAW-FR-TSQE: follow the event rather than polling.
  useEffect(() => {
    if (!taskId) return;
    let cancelled = false;
    const subscription = onTaskPublicationChanged((payload) => {
      if (!cancelled && payload.taskId === taskId) void reload();
    });
    return () => {
      cancelled = true;
      void subscription.then((unlisten) => unlisten());
    };
  }, [taskId, reload]);

  /**
   * One guarded call, with the outcome folded back into the tag and the band.
   *
   * `publishes` marks the calls that reach GitHub to create or update the
   * issue. NAW-FR-KDMW turns on that distinction: only those calls make a
   * publication "in progress", and an attempt found in the read is one that
   * stopped rather than one that is running.
   */
  const run = useCallback(
    async (
      work: () => Promise<PublicationOutcome | void>,
      publishes = false,
    ) => {
      if (!taskId || inFlight.current) return;
      inFlight.current = true;
      setBusy(true);
      if (publishes) setPublishing(true);
      setError(null);
      try {
        const outcome = await work();
        if (outcome && outcome.kind === "recoveryRequired") {
          setRecovery({
            issueNumber: outcome.issueNumber,
            issueUrl: outcome.issueUrl,
            marker: outcome.marker,
            mismatches: outcome.mismatches ?? [],
          });
        } else {
          setRecovery(null);
        }
      } catch (e) {
        setError(publicationErrorText(String(e)));
      } finally {
        inFlight.current = false;
        setBusy(false);
        setPublishing(false);
        await reload();
      }
    },
    [taskId, reload],
  );

  const begin = useCallback(async () => {
    if (!taskId || inFlight.current) return;
    inFlight.current = true;
    setBusy(true);
    setError(null);
    let resolution: PublicationRemoteResolution | null = null;
    try {
      resolution = await listPublicationRemotes(taskId);
    } catch (e) {
      setError(String(e));
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
    if (!resolution) return;
    // NAW-FR-DWKA: exactly one configured remote and a selection means there is
    // nothing to choose between, so the picker is not shown at all and the
    // chooser opens for that remote.
    if (resolution.remotes.length === 1 && resolution.selection) {
      await openChooser(resolution.selection, false);
      return;
    }
    setRemotes(resolution);
  }, [taskId, openChooser]);

  const confirmPicker = useCallback(
    async (remoteName: string, persist: boolean) => {
      if (!taskId) return;
      setRemotes(null);
      await openChooser(remoteName, persist);
    },
    [taskId, openChooser],
  );

  const confirmChooser = useCallback(
    async (choice: PublicationChoiceInput) => {
      // Checked before the chooser closes: a confirm that `run` would refuse
      // must not take the chooser away with it.
      if (!taskId || !chooser || inFlight.current) return;
      const { remoteName, persist } = chooser;
      closeChooser();
      logInfo(["frontend"], "publishing task to GitHub", {
        taskId,
        remoteName,
        persistRemote: persist,
        subIssue: choice.parentIssueNumber !== null,
      });
      await run(
        () =>
          publishTaskToGithub({
            taskId,
            remoteName,
            persistRemote: persist,
            publicationChoice: choice,
          }),
        true,
      );
    },
    [taskId, chooser, closeChooser, run],
  );

  const retry = useCallback(
    () => run(() => retryTaskPublication(taskId as string), true),
    [taskId, run],
  );

  const abandon = useCallback(
    () => run(() => cancelTaskPublicationAttempt(taskId as string)),
    [taskId, run],
  );

  const answerRecovery = useCallback(
    (choice: PublicationRecoveryChoice) =>
      run(() => resolveTaskPublicationConflict(taskId as string, choice), true),
    [taskId, run],
  );

  const cancelRecovery = useCallback(async () => {
    // The dialog closes when the cancel lands, not before: a cancel the backend
    // refused would otherwise leave the attempt `awaiting_choice` with the one
    // surface that answers it gone (NAW-FR-EOTB). `run` clears `recovery`
    // itself on a non-recovery outcome.
    await run(() => cancelTaskPublicationConflict(taskId as string));
  }, [taskId, run]);

  /**
   * NAW-FR-KMLN / NAW-FR-HKYL: one update call, single-flight. The tag and the
   * band do not take part: an update is not a publication, so it sets neither
   * `publishing` nor `error` (NAW-FR-PTYO, NAW-FR-KMFT).
   */
  const runUpdate = useCallback(
    async (updateClosed: boolean) => {
      if (!taskId || inFlight.current) return;
      inFlight.current = true;
      setBusy(true);
      logInfo(["frontend", "remote"], "updating task issue on GitHub", {
        taskId,
        updateClosed,
      });
      try {
        const outcome = await updateTaskOnGithub(taskId, updateClosed);
        if (outcome.kind === "issueClosed") {
          const current = view?.current;
          setClosedIssue({
            issueNumber: outcome.issueNumber,
            issueUrl: outcome.issueUrl,
            repository: current
              ? `${current.repositoryOwner}/${current.repositoryName}`
              : "",
          });
        }
      } catch (e) {
        // NAW-FR-KMFT / NTF-FR-RMJT: the toast carries the displayable text;
        // the code alone goes to the log, which holds no prompt text.
        logWarn(["frontend", "remote"], "task issue update failed", {
          taskId,
          error: String(e),
        });
        showToast(
          {
            key: UPDATE_FAILED_KEY,
            level: "Error",
            title: UPDATE_FAILED_TITLE,
            body: updateErrorText(String(e)),
            address: null,
          },
          { priority: true },
        );
      } finally {
        inFlight.current = false;
        setBusy(false);
        await reload();
      }
    },
    [taskId, reload, view],
  );

  const update = useCallback(() => runUpdate(false), [runUpdate]);

  const confirmClosedUpdate = useCallback(async () => {
    if (inFlight.current) return;
    setClosedIssue(null);
    await runUpdate(true);
  }, [runUpdate]);

  const openIssue = useCallback(
    (url: string) => {
      if (!taskId) return;
      void openPublicationIssue(taskId, url).catch((e) =>
        logError(["frontend"], "publication issue could not be opened", {
          taskId,
          error: String(e),
        }),
      );
    },
    [taskId],
  );

  if (!taskId) return EMPTY;

  return {
    view,
    remotes,
    recovery,
    chooser,
    busy,
    publishing,
    error,
    closedIssue,
    update,
    confirmClosedUpdate,
    cancelClosedUpdate: () => setClosedIssue(null),
    begin,
    closePicker: () => setRemotes(null),
    confirmPicker,
    closeChooser,
    confirmChooser,
    retry,
    abandon,
    answerRecovery,
    cancelRecovery,
    openIssue,
  };
}
