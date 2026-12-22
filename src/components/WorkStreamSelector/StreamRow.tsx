/**
 * One stream's row in the selector's listing (WSS-FR-SOAS).
 *
 * Everything the row says about a stream comes from what the backend reported:
 * how far ahead and behind its base it stands, what its update record holds,
 * the pull request of its runs, and which of its actions those permit
 * (WSS-FR-JBYF).
 *
 * A row offers **Create a PR**, **Update stream** and **Delete stream** in that
 * order, centered in the row (WSS-FR-TKMB, WSS-FR-KHGP). No operation merges a
 * stream on the author's machine: the pull request of a run is the one route
 * by which stream work reaches its target branch (RPR-FR-SHYE).
 */

import { useEffect, useRef } from "react";

import { openPullRequestReason } from "../../state/openPullRequests";
import type { PullRequestSummary, WorkStreamSummary } from "../../types";
import { canUpdateStream } from "../../types";
import { updateStateSentence } from "../StreamUpdateResolution";
import { DeleteConfirm } from "./DeleteConfirm";
import { PullRequestLine } from "./PullRequestLine";
import type { StreamPullRequest } from "./pullRequests";
import { namedPaths, type RowSurface, type RunningUpdate } from "./rows";
import { UpdateWindow, type UpdateDirtyRefusal } from "./UpdateWindow";

export interface StreamRowProps {
  summary: WorkStreamSummary;
  surface: RowSurface;
  busy: boolean;
  error: string | null;
  /** WSS-FR-PSXK: the name of the draft the run holding the stream works on. */
  busyDraftName: string | null;
  /** WSS-FR-BDMU: the update running in this stream, if one is. */
  update: RunningUpdate | null;
  /** WSS-FR-QSAF: which worktree an update of this stream was refused for. */
  updateDirty: UpdateDirtyRefusal | null;
  /** WSS-FR-CJYE: set where the update was refused for a revision that moved. */
  updateStale: string | null;
  onActivate: () => void;
  onOpenSurface: (next: RowSurface) => void;
  onRefused: (text: string) => void;
  onSettled: () => void;
  /** WSS-FR-WPGR: start the update with the strategy the author chose. */
  onStartUpdate: (
    summary: WorkStreamSummary,
    strategy: "merge_source" | "rebase_source",
  ) => void;
  onCancelUpdate: (streamId: string) => void;
  /** WSS-FR-AWRS: open the run the row read in the Runs panel. */
  onOpenRun: (runId: string) => void;
  /** WSS-FR-PLYQ: what the row read about the pull request of its newest `completed` run. */
  pullRequest?: StreamPullRequest;
  /** WSS-FR-GTQL: open the resolution window against the update record. */
  onResolveUpdate: () => void;
  onOpenChanges: () => void;
  /** WSS-FR-KHGP: open the Create a PR window for this stream. */
  onCreatePullRequest: (summary: WorkStreamSummary) => void;
  /** WSS-FR-OBZK: the open pull request whose head is the stream's branch. */
  openPullRequest?: PullRequestSummary | null;
  /** WSS-FR-ALEU: the stack of the stream's branch is being read. */
  readingStack?: boolean;
}

export function StreamRow({
  summary,
  surface,
  busy,
  error,
  busyDraftName,
  update,
  updateDirty,
  updateStale,
  onActivate,
  onOpenSurface,
  onRefused,
  onSettled,
  onStartUpdate,
  onCancelUpdate,
  onOpenRun,
  pullRequest,
  onResolveUpdate,
  onOpenChanges,
  onCreatePullRequest,
  openPullRequest = null,
  readingStack = false,
}: StreamRowProps) {
  const { stream, aheadOfBase, behindBase, queuedRunCount } = summary;
  const rowRef = useRef<HTMLDivElement | null>(null);
  // a refusal is said on this row, so the row comes back into view
  // when a refusal arrives. A refusal the row already showed when it mounted
  // moves nothing.
  const shownRefusal = useRef<unknown>(error);
  useEffect(() => {
    if (!error || error === shownRefusal.current) {
      shownRefusal.current = error;
      return;
    }
    shownRefusal.current = error;
    // jsdom has no scrollIntoView.
    rowRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [error]);
  // A surface that closes removes the control that held the focus. The row then
  // takes the focus, so it does not fall to the page. A row that mounts takes
  // nothing: only a change of these states does.
  // The surface is shared by every row, so a row reads only its own: another
  // row's confirmation moves no focus here.
  const ownSurface =
    surface.kind !== "none" && surface.streamId === stream.id ? surface.kind : "none";
  const focusStates = [error, ownSurface] as const;
  const lastFocusStates = useRef<readonly unknown[]>(focusStates);
  useEffect(() => {
    const changed = focusStates.some((value, at) => value !== lastFocusStates.current[at]);
    lastFocusStates.current = focusStates;
    if (!changed) return;
    const active = document.activeElement;
    if (active !== null && active !== document.body) return;
    if (!rowRef.current?.isConnected) return;
    rowRef.current.focus({ preventScroll: true });
    // The states above are the dependencies.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [error, ownSurface]);
  const held = Boolean(stream.busyRunId);
  const missing = stream.isMissing;
  // WSS-FR-PSXK / WSS-FR-OQYG: both disable the row's acts, and each says why
  // in words rather than by a colour or an absent control.
  const blocked = held || missing;
  // WSS-FR-FVKO: what the row renders about an update comes from the listing, so
  // work another window started, or that settled while this dropdown was
  // closed, renders here too.
  const updateRecord = summary.update ?? null;
  const updating = Boolean(update) || updateRecord?.state === "running";
  // WSS-FR-XRHT: one reconciliation of a stream is startable at a time.
  const running = updating;
  // WSS-FR-GTQL: and so does an update that stopped.
  const updateNeedsAuthor =
    !running &&
    (updateRecord?.state === "escalated" ||
      updateRecord?.state === "conflicted" ||
      updateRecord?.state === "cancelled" ||
      updateRecord?.state === "failed");
  // WSS-FR-HZVQ: Update is enabled only where the stream stands behind its base
  // and no run is queued on it or holds it.
  const updatable = canUpdateStream(summary) && !running;
  // WSS-FR-EPCH: Create a PR needs a commit the base branch lacks, and no run
  // or update holding the stream, and a stream that is not missing.
  // A busy, missing or updating row keeps the button, disabled, beside its status
  // (WSS-FR-PSXK, WSS-FR-OQYG, WSS-FR-BDMU).
  // WSS-FR-OBZK: and no open pull request with the stream's branch as its head.
  const proposable = aheadOfBase > 0 && !running && !blocked && !openPullRequest;
  const createPrReason = proposable
    ? undefined
    : createPullRequestDisabledReason(summary, {
        missing,
        held,
        updating,
        openPullRequest,
      });
  const createPrButton = (
    <button
      type="button"
      className="btn btn--ghost btn--sm stream-select__act"
      disabled={!proposable}
      aria-disabled={!proposable}
      aria-describedby={
        proposable ? undefined : `stream-create-pr-reason-${stream.id}`
      }
      data-testid={`stream-create-pr-${stream.id}`}
      title={createPrReason}
      aria-busy={readingStack || undefined}
      onClick={() => {
        // WSS-FR-ALEU: a second activation while the stack is read starts nothing.
        if (readingStack) return;
        onCreatePullRequest(summary);
      }}
    >
      {readingStack ? "Reading the stack…" : "Create a PR"}
    </button>
  );
  // WSS-FR-EPCH: where the button stands, its reason stands in words beside it.
  const createPrReasonLine = !proposable && (
    <p
      id={`stream-create-pr-reason-${stream.id}`}
      className="stream-select__meta t-muted"
      data-testid={`stream-create-pr-reason-${stream.id}`}
    >
      {createPrReason}
    </p>
  );
  const idleActions =
    !updating && !updateNeedsAuthor && !blocked && surface.kind === "none";

  return (
    <div ref={rowRef} tabIndex={-1} className="stream-select__row" data-testid={`stream-row-${stream.id}`}>
      <button
        type="button"
        role="menuitem"
        className="stream-select__open"
        disabled={blocked || busy || running}
        aria-label={`Open the work stream ${stream.name}`}
        onClick={onActivate}
      >
        <span className="stream-select__name">{stream.name}</span>
        <span className="stream-select__branch" title={stream.branch}>
          {stream.branch}
        </span>
        {/* WSS-FR-SOAS: ahead, behind and queued, all from the listing. */}
        <span className="stream-select__meta t-muted">
          {aheadOfBase} ahead of {stream.baseBranch} · {behindBase} behind ·{" "}
          {queuedRunCount} queued
        </span>
      </button>

      {/* WSS-FR-PSXK: the busy line replaces the idle actions. Only Create a PR
          stays, disabled, so the row says in words why it is refused. */}
      {held && (
        <p className="badge badge--warn" role="status">
          Busy — {busyDraftName ? `“${busyDraftName}”` : "a run"} is working in it
        </p>
      )}
      {missing && (
        <p className="badge badge--warn" role="status">
          Missing — its working copy is gone.
          {(held || queuedRunCount > 0) &&
            " Discard its run in Runs, and the stream is removed."}
        </p>
      )}
      {/* WSS-FR-NIRW: the row keeps Delete stream, so this is no dead end. */}
      {summary.branchMissing && (
        <p className="badge badge--warn" role="status">
          {idleActions
            ? "Branch gone — Delete stream removes this stream."
            : "Branch gone."}
        </p>
      )}
      {blocked && !updating && (
        <>
          <div className="stream-select__row-actions">{createPrButton}</div>
          {createPrReasonLine}
        </>
      )}

      {/* WSS-FR-PLYQ / WSS-FR-RKNV / WSS-FR-PXYB / WSS-FR-PWJM / WSS-FR-KUHU: the
          target branch and the pull request of the stream's runs, in words. */}
      <PullRequestLine summary={summary} entry={pullRequest} onOpenRun={onOpenRun} />

      {/* WSS-FR-BDMU: an updating stream says so, names the strategy, says which
          turn it is on, and offers the one action that stops it. */}
      {updating && (
        <>
          <p
            className="badge badge--accent"
            role="status"
            data-testid={`stream-update-running-${stream.id}`}
          >
            Updating{" "}
            {strategyWord(update?.progress?.strategy ?? updateRecord?.strategy)}
            {update?.progress
              ? ` — turn ${update.progress.turn} of ${update.progress.turnsMax}`
              : " — reconciling with the source branch"}
          </p>
          {update?.progress && update.progress.reconcilingPaths.length > 0 && (
            <p
              className="stream-select__meta t-muted"
              title={update.progress.reconcilingPaths.join(", ")}
            >
              {update.progress.reconcilingPaths.join(", ")}
            </p>
          )}
          <div className="stream-select__row-actions">
            {createPrButton}
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              data-testid={`stream-update-cancel-${stream.id}`}
              onClick={() => onCancelUpdate(stream.id)}
            >
              Cancel update
            </button>
          </div>
          {createPrReasonLine}
        </>
      )}

      {/* WSS-FR-GTQL: an update that stopped. Its actions reach
          the update record's own operations alone (WSS-FR-PMYA). */}
      {updateNeedsAuthor && updateRecord && (
        <>
          <p
            className={
              updateRecord.state === "escalated"
                ? "badge badge--warn"
                : "badge badge--danger"
            }
            role="status"
            data-testid={`stream-update-state-${stream.id}`}
          >
            {updateRecord.state === "escalated" ? "Asks you" : "Update stopped"}
          </p>
          <p className="stream-select__meta t-muted">
            {updateStateSentence(updateRecord)}
          </p>
          {updateRecord.conflicts.length > 0 && (
            <p
              className="stream-select__meta t-muted"
              title={updateRecord.conflicts.map((c) => c.path).join(", ")}
            >
              {namedPaths(updateRecord.conflicts.map((c) => c.path))}
            </p>
          )}
          <div className="stream-select__row-actions">
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              data-testid={`stream-update-open-${stream.id}`}
              onClick={onResolveUpdate}
            >
              {updateRecord.state === "escalated" ? "Answer…" : "Review update…"}
            </button>
          </div>
        </>
      )}

      {/* WSS-FR-TKMB / WSS-FR-KHGP: Create a PR, then Update, then Delete. A
          control the stream has no work for stays in place and disabled, so the
          actions of two rows stand in one column. */}
      {idleActions && (
        <div className="stream-select__row-actions stream-select__row-actions--idle">
          {createPrButton}
          <button
            type="button"
            className="btn btn--ghost btn--sm stream-select__act"
            disabled={!updatable}
            data-testid={`stream-update-${stream.id}`}
            title={updateDisabledReason(summary, running)}
            onClick={() => onOpenSurface({ kind: "update", streamId: stream.id })}
          >
            Update stream
          </button>
          <button
            type="button"
            className="btn btn--ghost btn--sm stream-select__act"
            data-testid={`stream-delete-${stream.id}`}
            onClick={() => onOpenSurface({ kind: "delete", streamId: stream.id })}
          >
            Delete stream
          </button>
        </div>
      )}

      {idleActions && createPrReasonLine}

      {!update && surface.kind === "update" && surface.streamId === stream.id && (
        <UpdateWindow
          summary={summary}
          dirty={updateDirty}
          stale={updateStale}
          onCancel={() => onOpenSurface({ kind: "none" })}
          onStart={onStartUpdate}
          onOpenChanges={onOpenChanges}
        />
      )}
      {surface.kind === "delete" && surface.streamId === stream.id && (
        <DeleteConfirm
          summary={summary}
          onCancel={() => onOpenSurface({ kind: "none" })}
          onRefused={onRefused}
          onSettled={onSettled}
          pullRequestMerged={pullRequest?.status?.pullRequest?.state === "merged"}
        />
      )}

      {error && (
        <p className="stream-select__error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

/** WSS-FR-BDMU: which direction the running update reconciles in, in words. */
function strategyWord(strategy: string | undefined): string {
  return strategy === "rebase_source"
    ? "by rebase"
    : "by merging the source";
}

/**
 * WSS-FR-HZVQ: why **Update stream** is disabled, in words rather than by a state the
 * author has to infer from a greyed control.
 */
function updateDisabledReason(
  summary: WorkStreamSummary,
  running: boolean,
): string | undefined {
  if (running) return "This stream is already updating.";
  if (summary.stream.busyRunId) return "A run is working in this stream.";
  if (summary.queuedRunCount > 0) return "Runs are queued on this stream.";
  if (summary.behindBase === 0)
    return `This stream is up to date with ${summary.stream.baseBranch}.`;
  return undefined;
}

/**
 * WSS-FR-EPCH: why **Create a PR** is disabled, in words: the stream is missing,
 * a run or an update holds it, or it holds no commit its base branch lacks (it
 * was merged or never advanced).
 */
function createPullRequestDisabledReason(
  summary: WorkStreamSummary,
  state: {
    missing: boolean;
    held: boolean;
    updating: boolean;
    openPullRequest: PullRequestSummary | null;
  },
): string {
  if (state.missing) return `${summary.stream.name} is missing.`;
  if (state.held) return "A run is working in this stream.";
  if (state.updating) return `Updating ${summary.stream.name}.`;
  if (state.openPullRequest) return openPullRequestReason(state.openPullRequest);
  return `Nothing to propose: this stream holds no commit that ${summary.stream.baseBranch} lacks.`;
}
