/**
 * One stream's row in the selector's listing (WSS-FR-SOAS).
 *
 * Everything the row says about a stream comes from what the backend reported:
 * how far ahead and behind its base it stands, what its update record holds,
 * the pull request of its runs, and which of its actions those permit
 * (WSS-FR-JBYF).
 *
 * A row is a stack of lines with one left edge: the name with its badge and its
 * icon actions, the branch and its distance from the base, then one line for
 * each thing the row has to say (WSS-FR-SJKS). No operation merges a
 * stream on the author's machine: the pull request of a run is the one route
 * by which stream work reaches its target branch (RPR-FR-SHYE).
 */

import { useEffect, useRef } from "react";

import type { PullRequestSummary, WorkStreamSummary } from "../../types";
import { updateStateSentence } from "../StreamUpdateResolution";
import { DeleteConfirm } from "./DeleteConfirm";
import { PullRequestLine } from "./PullRequestLine";
import type { StreamPullRequest } from "./pullRequests";
import { RowActions } from "./RowActions";
import { RowLine } from "./RowLine";
import { namedPaths, type RowSurface, type RunningUpdate } from "./rows";
import { baseGapWords, rowBadge, shortBranch, waitingRunCount } from "./rowWords";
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
  const { stream, queuedRunCount } = summary;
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
  // WSS-FR-PSXK / WSS-FR-OQYG: such a row shows no action, and a line says why.
  const blocked = held || missing;
  // WSS-FR-FVKO: what the row renders about an update comes from the listing, so
  // work another window started, or that settled while this dropdown was
  // closed, renders here too.
  const updateRecord = summary.update ?? null;
  // WSS-FR-XRHT: one reconciliation of a stream is startable at a time.
  const updating = Boolean(update) || updateRecord?.state === "running";
  // WSS-FR-GTQL: and so does an update that stopped.
  const updateNeedsAuthor =
    !updating &&
    (updateRecord?.state === "escalated" ||
      updateRecord?.state === "conflicted" ||
      updateRecord?.state === "cancelled" ||
      updateRecord?.state === "failed");
  // WSS-FR-HLNM: what another row has open changes nothing here.
  const idleActions =
    !updating && !updateNeedsAuthor && !blocked && ownSurface === "none";
  const badge = rowBadge({
    missing,
    branchMissing: Boolean(summary.branchMissing),
    updating,
    held,
    stopped: updateNeedsAuthor ? updateRecord?.state : undefined,
  });
  const waiting = waitingRunCount(summary);
  const badgeId = `stream-badge-${stream.id}`;
  const factsId = `stream-facts-${stream.id}`;
  const reconciling = update?.progress?.reconcilingPaths ?? [];
  const unsettled = updateRecord?.conflicts.map((conflict) => conflict.path) ?? [];

  return (
    <div ref={rowRef} tabIndex={-1} className="stream-select__row" data-testid={`stream-row-${stream.id}`}>
      <div className="stream-select__head">
        <button
          type="button"
          role="menuitem"
          className="stream-select__open"
          disabled={blocked || busy || updating}
          aria-label={`Open the work stream ${stream.name}`}
          aria-describedby={badge ? `${badgeId} ${factsId}` : factsId}
          onClick={onActivate}
        >
          <span className="stream-select__title">
            <span className="stream-select__name" title={stream.name}>
              {stream.name}
            </span>
            {badge && (
              <span
                id={badgeId}
                className={`badge badge--${badge.tone}`}
                data-testid={`stream-badge-${stream.id}`}
              >
                {badge.text}
              </span>
            )}
          </span>
          {/* WSS-FR-SOAS / WSS-FR-FUHC: the branch and its distance from the base. */}
          <span id={factsId} className="stream-select__facts">
            <span className="stream-select__branch" title={stream.branch} aria-hidden="true">
              {shortBranch(stream.branch)}
            </span>
            <span className="sr-only">{stream.branch}</span>
            <span className="stream-select__gap">
              · {baseGapWords(summary)}
            </span>
          </span>
        </button>
        {idleActions && (
          <RowActions
            summary={summary}
            openPullRequest={openPullRequest}
            readingStack={readingStack}
            onCreatePullRequest={() => onCreatePullRequest(summary)}
            onUpdate={() => onOpenSurface({ kind: "update", streamId: stream.id })}
            onDelete={() => onOpenSurface({ kind: "delete", streamId: stream.id })}
          />
        )}
      </div>

      {missing && (
        <RowLine>
          Its working copy is gone.
          {(held || queuedRunCount > 0) &&
            " Discard its run in Runs, and the stream is removed."}
        </RowLine>
      )}
      {/* WSS-FR-NIRW: the row keeps Delete stream, so this is no dead end. */}
      {summary.branchMissing && (
        <RowLine>
          Its branch is gone.
          {idleActions && " Delete stream removes this stream."}
        </RowLine>
      )}
      {/* WSS-FR-PSXK / WSS-FR-FUHC: the run that holds the stream, then the
          runs that wait behind it. */}
      {held ? (
        <RowLine>
          {busyDraftName ? `“${busyDraftName}”` : "A run"} is working in it
          {waiting > 0 && ` · ${waiting} queued`}
        </RowLine>
      ) : (
        waiting > 0 && (
          <RowLine>
            {waiting} {waiting === 1 ? "run" : "runs"} queued
          </RowLine>
        )
      )}

      {/* WSS-FR-PLYQ / WSS-FR-PXYB / WSS-FR-PWJM / WSS-FR-KUHU: the pull request
          of the stream's runs, in words. */}
      <PullRequestLine summary={summary} entry={pullRequest} onOpenRun={onOpenRun} />

      {/* WSS-FR-BDMU: the strategy, the turn it is on, and the one action that
          stops it. The badge says the state, so the line says it to a screen
          reader alone. */}
      {updating && (
        <>
          <RowLine
            testId={`stream-update-running-${stream.id}`}
            action={
              <button
                type="button"
                className="stream-select__link"
                data-testid={`stream-update-cancel-${stream.id}`}
                onClick={() => onCancelUpdate(stream.id)}
              >
                Cancel update
              </button>
            }
          >
            <span className="sr-only">Updating. </span>
            {strategyWords(update?.progress?.strategy ?? updateRecord?.strategy)}
            {update?.progress &&
              `, turn ${update.progress.turn} of ${update.progress.turnsMax}`}
          </RowLine>
          {reconciling.length > 0 && (
            <RowLine announced={false} title={reconciling.join(", ")}>
              {namedPaths(reconciling)}
            </RowLine>
          )}
        </>
      )}

      {/* WSS-FR-GTQL: an update that stopped. Its action reaches the update
          record's own operations alone (WSS-FR-PMYA). */}
      {updateNeedsAuthor && updateRecord && (
        <>
          <RowLine
            action={
              <button
                type="button"
                className="stream-select__link"
                data-testid={`stream-update-open-${stream.id}`}
                onClick={onResolveUpdate}
              >
                {updateRecord.state === "escalated" ? "Answer…" : "Review update…"}
              </button>
            }
          >
            {updateStateSentence(updateRecord)}
          </RowLine>
          {unsettled.length > 0 && (
            <RowLine announced={false} title={unsettled.join(", ")}>
              {namedPaths(unsettled)}
            </RowLine>
          )}
        </>
      )}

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
function strategyWords(strategy: string | undefined): string {
  return strategy === "rebase_source" ? "By rebase" : "By merging the source";
}
