/**
 * The main window's one transfer — a push or a pull: its running state, its
 * transcript, and the branch's standing against its remote
 * (`specifications/ui/GIT-git.md` GIT-FR-QMYB).
 *
 * The top-chrome **Push** control, the top-chrome pull control, the Git panel's
 * **Push** and **Pull**, and the Changes panel's **Push** start one of two
 * transfers. They read one state from here, so a transfer started by any of
 * them makes every other one unavailable, and every output line lands in one
 * transcript that the Git panel renders. The state lives above the panels
 * because a transfer started while the Git panel is closed must still be in its
 * output area when the panel opens.
 *
 * Nothing here writes to the diagnostic Logs panel. A push failure is a
 * transfer outcome, and it belongs in the transcript (GIT-FR-IMSH).
 */
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";

import * as api from "../api";
import { coalescedRun } from "../coalescedRun";
import {
  ensureMainBranchWrite,
  runMainBranchWrite,
  WRITE_CANCELLED,
} from "../state/mainBranchWrite";
import {
  onChangesUpdated,
  onGitOperationFinished,
  onGitOutputLine,
} from "../events";
import { tokenErrorMessage } from "../components/GithubTokens";
import { logDebug } from "../logging";
import { GITHUB_TOKEN_ERRORS } from "../types";
import type {
  PullOutcome,
  PullReconcileOutcome,
  PullStrategy,
  UpstreamSyncState,
} from "../types";
import { onResync } from "../state/resync";

/** How a push that did not complete ended, as the three controls tell it apart. */
export type PushFailure =
  /** GIT-FR-QMYB: another push was running, so no command was invoked. */
  | { ok: false; cause: "busy" }
  /** GTC-FR-10: tokens are stored but the project names none. */
  | { ok: false; cause: "selection_required"; error: string }
  /** GTC-FR-10: no token is stored at all. */
  | { ok: false; cause: "token_missing"; error: string }
  /** CHG-FR-ATLJ: the author did not confirm a push to a main branch. */
  | { ok: false; cause: "cancelled"; error: string }
  | { ok: false; cause: "failed"; error: string };

export type PushOutcome = { ok: true } | PushFailure;

/** Which transfer runs (GIT-FR-QMYB). An update from main is one too. */
export type TransferOperation = "push" | "pull" | "update";

/**
 * How a pull call ended. A pull that ran answers its outcome, a refused one
 * included (GTC-FR-QHMT); only a busy transfer or a rejection is a failure.
 */
export type PullCall =
  | { ok: true; outcome: PullOutcome }
  | { ok: false; cause: "busy" }
  | { ok: false; cause: "failed"; error: string };

/** How a reconcile call ended (GTC-FR-NJUY). */
export type ReconcileCall =
  | { ok: true; outcome: PullReconcileOutcome }
  | { ok: false; cause: "busy" }
  | { ok: false; cause: "failed"; error: string };

export interface GitTransfer {
  /** CHG-FR-37: the branch's standing against its upstream, `null` when unread. */
  sync: UpstreamSyncState | null;
  /** GIT-FR-QMYB: a transfer is running, whichever control started it. */
  running: boolean;
  /** GIT-FR-QMYB: which transfer runs, `null` while none does. */
  operation: TransferOperation | null;
  /** GIT-FR-PZIE: the push/pull output area's lines. */
  lines: string[];
  /**
   * GIT-FR-QMYB: invoke `"push current branch"` unless a push is running.
   * Resolves with how it ended; the typed token causes are left to the caller
   * because each control answers them its own way (GIT-FR-10, CHG-FR-45).
   */
  pushBranch: () => Promise<PushOutcome>;
  /** GIT-FR-QMYB / WTS-FR-30: invoke `"pull current branch"` unless a transfer runs. */
  pullBranch: () => Promise<PullCall>;
  /**
   * GIT-FR-RCDL: invoke `"reconcile pull"` at the tips the author was shown,
   * unless a transfer runs.
   */
  reconcilePull: (
    strategy: PullStrategy,
    localTip: string,
    remoteTip: string,
  ) => Promise<ReconcileCall>;
  /**
   * GIT-FR-QMYB / UFM-FR-TSTV: invoke `"update from default branch"` for the
   * worktree at `worktreePath`, unless a transfer runs.
   */
  updateFromDefaultBranch: (
    worktreePath: string,
    strategy: PullStrategy,
    localTip: string,
    defaultTip: string,
  ) => Promise<ReconcileCall>;
  /** UFM-FR-ZTWU: the worktree an update runs for, `null` while none does. */
  updatingWorktree: string | null;
  /** CHG-FR-38: read the standing again. */
  refreshSync: () => void;
}

/** The text of a rejected invocation. */
function rejection(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

/** The two typed causes of GTC-FR-10 end a push that made no network request. */
function isTokenCause(error: string): boolean {
  return (
    error.includes(GITHUB_TOKEN_ERRORS.selectionRequired) ||
    error.includes(GITHUB_TOKEN_ERRORS.tokenMissing)
  );
}

interface TransferStateOptions {
  /** False makes the hook inert, so a consumer under a provider owns no state. */
  enabled: boolean;
  /** GIT-FR-XXLE: no read is made outside a Git repository. */
  inRepository?: boolean;
  /** GIT-FR-QMYB: a change discards the transcript and the running state. */
  resetKey?: string;
}

/** The state itself. The provider calls it once for the whole window. */
export function useGitTransferState({
  enabled,
  inRepository = true,
  resetKey = "",
}: TransferStateOptions): GitTransfer {
  // The standing is kept with the key it was read under, so the render that
  // follows a worktree change never offers a push on the previous branch's state.
  const [read, setRead] = useState<{
    key: string;
    state: UpstreamSyncState | null;
  }>({ key: resetKey, state: null });
  const sync = read.key === resetKey ? read.state : null;
  const setSync = useCallback(
    (state: UpstreamSyncState | null) => setRead({ key: resetKey, state }),
    [resetKey],
  );
  const [syncEpoch, setSyncEpoch] = useState(0);
  const [operation, setOperation] = useState<TransferOperation | null>(null);
  const running = operation !== null;
  const [lines, setLines] = useState<string[]>([]);
  // The ref is the gate and the state is what renders: two activations in one
  // tick both see the state as idle, and only the ref tells the second one.
  const runningRef = useRef(false);
  /** The transfer that runs, so an update keeps its name while its pull lines arrive. */
  const operationRef = useRef<TransferOperation | null>(null);
  const [updatingWorktree, setUpdatingWorktree] = useState<string | null>(null);
  /** CHG-FR-ATLJ: a push waits for the branch write guard. */
  const askingRef = useRef(false);
  /** The transfers whose answer this window waits for. */
  const awaitedRef = useRef(0);

  const setRunningNow = useCallback(
    (next: boolean, which: TransferOperation = "push") => {
      runningRef.current = next;
      operationRef.current = next ? which : null;
      setOperation(next ? which : null);
    },
    [],
  );

  const refreshSync = useCallback(() => setSyncEpoch((n) => n + 1), []);

  // RNC-FR-SYNC: the end of a transfer that another route started can be missed
  // while a remote connection is lost. One of this window ends with its answer.
  useEffect(
    () =>
      onResync(() => {
        if (awaitedRef.current === 0) setRunningNow(false);
        refreshSync();
      }),
    [refreshSync, setRunningNow],
  );

  // GIT-FR-QMYB: a project or worktree change discards the transcript. The
  // running state stays: a push already started keeps running in the backend,
  // and no control may start a second one before it ends.
  const firstKey = useRef(resetKey);
  useEffect(() => {
    if (!enabled || firstKey.current === resetKey) return;
    firstKey.current = resetKey;
    setLines([]);
    refreshSync();
  }, [enabled, resetKey, refreshSync]);

  // CHG-FR-38 / GTC-FR-21: read from local refs alone, so this reaches no remote.
  // CHG-FR-RUAG: every read takes a ticket, and only the newest read started
  // may commit, so a slow older read never replaces a newer answer.
  const syncSeq = useRef(0);
  const readSync = useCallback(async () => {
    const ticket = ++syncSeq.current;
    try {
      const s = await Promise.resolve().then(() => api.getUpstreamSyncState());
      if (ticket === syncSeq.current) setSync(s ?? null);
    } catch {
      // No branch, or not a repository. Push stays unavailable rather than
      // being offered on a state no control can describe.
      logDebug(["frontend"], "upstream sync state unavailable");
      if (ticket === syncSeq.current) setSync(null);
    }
  }, [setSync]);

  useEffect(() => {
    if (!enabled) return;
    if (!inRepository) {
      syncSeq.current += 1;
      setSync(null);
      return;
    }
    void readSync();
    return () => {
      syncSeq.current += 1;
    };
  }, [enabled, inRepository, syncEpoch, setSync, readSync]);

  // CHG-FR-38: a commit landing makes the branch pushable.
  // CHG-FR-RUAG: one event-driven read in flight at a time, and one more after
  // it for any burst of events.
  useEffect(() => {
    if (!enabled || !inRepository) return;
    const runner = coalescedRun(readSync);
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void onChangesUpdated(() => runner.run()).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      runner.dispose();
      unlisten?.();
    };
  }, [enabled, inRepository, readSync]);

  // GTC-FR-04 / GTC-FR-22: both channels are surface-agnostic, so a push begun
  // by any control — or by the graduation driver — arrives here the same way.
  useEffect(() => {
    if (!enabled) return;
    const unlisteners: (() => void)[] = [];
    let cancelled = false;
    const keep = (fn: () => void) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    };
    void onGitOutputLine((payload) => {
      // GTC-FR-ZRIS: an update streams under the operation `pull`, and it
      // stays an update while its lines arrive.
      const own = runningRef.current && operationRef.current === "update";
      if (!own && (payload.operation === "push" || payload.operation === "pull"))
        setRunningNow(true, payload.operation);
      setLines((prev) => [...prev, payload.line]);
    }).then(keep);
    void onGitOperationFinished((payload) => {
      setRunningNow(false);
      // A completed transfer moves the branch's standing against its remote.
      refreshSync();
      const cause = payload.error ?? "unknown error";
      const failure = isTokenCause(cause) ? tokenErrorMessage(cause) : cause;
      setLines((prev) => [
        ...prev,
        payload.ok
          ? `${payload.operation} finished`
          : `${payload.operation} failed: ${failure}`,
      ]);
    }).then(keep);
    return () => {
      cancelled = true;
      for (const fn of unlisteners) fn();
    };
  }, [enabled, refreshSync, setRunningNow]);

  const pushBranch = useCallback(async (): Promise<PushOutcome> => {
    if (runningRef.current || askingRef.current) return { ok: false, cause: "busy" };
    // CHG-FR-ATLJ / MBW-FR-RMCO: the guard is read, and a confirmation taken,
    // before the transfer shows as running. A second push while it is asked
    // for is busy, as one while a push runs is.
    askingRef.current = true;
    let allowed = false;
    try {
      allowed = await ensureMainBranchWrite("push");
    } finally {
      askingRef.current = false;
    }
    if (!allowed) return { ok: false, cause: "cancelled", error: "main_branch_write_cancelled" };
    setRunningNow(true);
    awaitedRef.current += 1;
    try {
      const pushed = await runMainBranchWrite("push", () => api.pushCurrentBranch(), {
        ensured: true,
      });
      if (pushed === WRITE_CANCELLED)
        return { ok: false, cause: "cancelled", error: "main_branch_write_cancelled" };
      return { ok: true };
    } catch (e) {
      const raw = rejection(e);
      if (raw.includes(GITHUB_TOKEN_ERRORS.selectionRequired))
        return { ok: false, cause: "selection_required", error: raw };
      if (raw.includes(GITHUB_TOKEN_ERRORS.tokenMissing))
        return { ok: false, cause: "token_missing", error: raw };
      return { ok: false, cause: "failed", error: raw };
    } finally {
      // The terminal event clears this too. Clearing here as well covers an
      // invocation rejected before the backend emitted anything.
      awaitedRef.current -= 1;
      setRunningNow(false);
      refreshSync();
    }
  }, [refreshSync, setRunningNow]);

  const pullBranch = useCallback(async (): Promise<PullCall> => {
    if (runningRef.current) return { ok: false, cause: "busy" };
    setRunningNow(true, "pull");
    awaitedRef.current += 1;
    try {
      return { ok: true, outcome: await api.pullCurrentBranch() };
    } catch (e) {
      return { ok: false, cause: "failed", error: rejection(e) };
    } finally {
      awaitedRef.current -= 1;
      setRunningNow(false);
      refreshSync();
    }
  }, [refreshSync, setRunningNow]);

  const reconcilePull = useCallback(
    async (
      strategy: PullStrategy,
      localTip: string,
      remoteTip: string,
    ): Promise<ReconcileCall> => {
      if (runningRef.current) return { ok: false, cause: "busy" };
      setRunningNow(true, "pull");
      try {
        const outcome = await api.reconcilePull(strategy, localTip, remoteTip);
        return { ok: true, outcome };
      } catch (e) {
        return { ok: false, cause: "failed", error: rejection(e) };
      } finally {
        setRunningNow(false);
        refreshSync();
      }
    },
    [refreshSync, setRunningNow],
  );

  const updateFromDefaultBranch = useCallback(
    async (
      worktreePath: string,
      strategy: PullStrategy,
      localTip: string,
      defaultTip: string,
    ): Promise<ReconcileCall> => {
      if (runningRef.current) return { ok: false, cause: "busy" };
      setRunningNow(true, "update");
      setUpdatingWorktree(worktreePath);
      try {
        const outcome = await api.updateFromDefaultBranch(
          worktreePath,
          strategy,
          localTip,
          defaultTip,
        );
        return { ok: true, outcome };
      } catch (e) {
        return { ok: false, cause: "failed", error: rejection(e) };
      } finally {
        setRunningNow(false);
        setUpdatingWorktree(null);
        refreshSync();
      }
    },
    [refreshSync, setRunningNow],
  );

  return {
    sync,
    running,
    operation,
    lines,
    pushBranch,
    pullBranch,
    reconcilePull,
    updateFromDefaultBranch,
    updatingWorktree,
    refreshSync,
  };
}

const GitTransferContext = createContext<GitTransfer | null>(null);

export function GitTransferProvider({
  value,
  children,
}: {
  value: GitTransfer;
  children: ReactNode;
}) {
  return (
    <GitTransferContext.Provider value={value}>
      {children}
    </GitTransferContext.Provider>
  );
}

/**
 * The window's push state. Under a provider every consumer shares the
 * provider's state; with none — a panel rendered alone — the consumer owns a
 * state of its own, which is the one behaviour a standalone panel always had.
 */
export function useGitTransfer(): GitTransfer {
  const shared = useContext(GitTransferContext);
  const own = useGitTransferState({ enabled: shared === null });
  return shared ?? own;
}
