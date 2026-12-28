/**
 * The Ready issues section of the Git panel (`GIT-git.md` GIT-FR-OGHO through
 * GIT-FR-TZUI).
 *
 * It renders the window's GitHub polling view and offers its actions. It holds
 * no schedule and no claim of its own: both belong to `useGithubPolling`, which
 * the window mounts, because this panel is mounted only while it shows
 * (GIT-FR-CVSB).
 */
import { useEffect } from "react";

import type { GithubPollingController } from "../hooks/useGithubPolling";
import {
  formatInstant,
  githubPollingErrorMessage,
  readyIssuesState,
  refreshAvailable,
} from "../state/githubPolling";
import type {
  GithubPendingClaim,
  GithubPollingView,
  GithubReadyIssue,
  GithubShadowTaskRow,
} from "../types";
import { rateLimitMessage } from "../rateLimitError";
import { Icon } from "./icons";

/** What the shell hands the Git panel for this section. */
export interface ReadyIssuesBinding {
  polling: GithubPollingController;
  /** GIT-FR-HNGQ: the route to the GitHub polling section of Project settings. */
  onOpenProjectSettings: () => void;
}

interface ReadyIssuesProps extends ReadyIssuesBinding {
  /** GIT-FR-OZYT: open a shadow task's New Artifact tab. */
  onOpenTask?: (taskId: string) => void;
}

/** GIT-FR-OZYT: a shadow task's status, in words. */
function shadowStatusText(row: GithubShadowTaskRow): string {
  if (row.status === "graduated") return "Implemented";
  return row.locked ? "Implementing" : "GitHub issue, ready to implement";
}

const repoOf = (owner: string, name: string) => `${owner}/${name}`;

/**
 * The count the Git panel's section control shows: the unclaimed ready issues.
 */
export function readyIssueCount(view: GithubPollingView | null): number | null {
  if (!view || view.readyIssues.length === 0) return null;
  return view.readyIssues.length;
}

/**
 * The narrow column of the section: what the window polls and when. It states
 * the configuration in words, so the wide column can hold the rows alone.
 */
export function ReadyIssuesSummary({ polling }: { polling: GithubPollingController }) {
  const view = polling.view;
  if (!view) return null;
  const minutes = view.settings.intervalMinutes;
  return (
    <div className="ready-issues__summary t-ui-xs" data-testid="ready-issues-summary">
      <div>
        <span className="t-muted">Project </span>
        {view.settings.projectNodeId === null
          ? "none selected"
          : (view.configuration.projectTitle ?? "selected")}
      </div>
      <div>
        <span className="t-muted">Repository </span>
        {view.repository
          ? repoOf(view.repository.owner, view.repository.name)
          : "not resolved"}
      </div>
      <div>
        <span className="t-muted">Polling </span>
        {minutes === null
          ? "off — Refresh only"
          : `every ${minutes} ${minutes === 1 ? "minute" : "minutes"}`}
      </div>
      <div>
        <span className="t-muted">Last poll </span>
        {formatInstant(view.lastSuccessAt)}
      </div>
    </div>
  );
}

/** GIT-FR-HNGQ / GIT-FR-RUAH / GIT-FR-LUSE … GIT-FR-RYPO: the wide column. */
export function ReadyIssues({ polling, onOpenProjectSettings, onOpenTask }: ReadyIssuesProps) {
  const { view, rowBusy, rowErrors } = polling;

  // GIT-FR-OGHO: the view is read when the section mounts, and again on every
  // `"github polling changed"` — which the window's hook follows.
  useEffect(() => {
    void polling.reload();
    // Mount-only.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const inFlight = polling.pollInFlight || view?.polling === true;
  const canRefresh = refreshAvailable(view);
  const state = readyIssuesState(view, polling.pollInFlight);

  /** GIT-FR-RYPO: a disabled Refresh states why, in words. */
  const refreshReason = inFlight
    ? "A poll is running"
    : !view
      ? "The polling state is not read yet"
      : view.settings.projectNodeId === null
        ? "No GitHub Project is selected"
        : view.configuration.state === "invalid"
          ? "The polling configuration has an error"
          : null;

  const settingsRoute = (
    <button
      type="button"
      className="btn btn--default btn--sm"
      onClick={onOpenProjectSettings}
    >
      Open GitHub Project settings
    </button>
  );

  const rowError = (issueNumber: number) =>
    rowErrors.get(issueNumber) ? (
      <p className="ready-issues__row-error t-ui-xs" role="alert">
        {rowErrors.get(issueNumber)}
      </p>
    ) : null;

  const taskRow = (task: GithubReadyIssue) => {
    const busy = rowBusy.get(task.issueNumber);
    return (
      <li
        key={`task:${task.issueNumber}`}
        className="ready-issues__row"
        data-testid={`ready-issue-${task.issueNumber}`}
      >
        <div className="ready-issues__row-main">
          <span className="ready-issues__title">{task.title}</span>
          <span className="ready-issues__meta t-ui-xs">
            {repoOf(task.repositoryOwner, task.repositoryName)} · #{task.issueNumber}
          </span>
          <span className="badge badge--ok">{task.status}</span>
        </div>
        <div className="ready-issues__row-actions">
          <button
            type="button"
            className="ready-issues__link t-ui-xs"
            disabled={busy !== undefined}
            aria-label={`Open issue #${task.issueNumber} ${task.title} on GitHub`}
            title={task.url}
            onClick={() => polling.openTaskIssue(task.issueNumber)}
          >
            Issue #{task.issueNumber} ↗
          </button>
          <button
            type="button"
            className="btn btn--primary btn--sm"
            disabled={busy !== undefined}
            aria-busy={busy === "claim" || undefined}
            aria-label={`${busy === "claim" ? "Claiming" : "Claim and implement"} #${task.issueNumber} ${task.title}`}
            onClick={() => void polling.claim(task.issueNumber)}
          >
            {busy === "claim" ? "Claiming…" : "Claim and implement"}
          </button>
        </div>
        {rowError(task.issueNumber)}
      </li>
    );
  };

  const pendingRow = (claim: GithubPendingClaim) => {
    const busy = rowBusy.get(claim.issueNumber);
    return (
      <li
        key={`pending:${claim.issueNumber}`}
        className="ready-issues__row"
        data-testid={`pending-claim-${claim.issueNumber}`}
      >
        <div className="ready-issues__row-main">
          <span className="ready-issues__title">
            Claim of issue #{claim.issueNumber} is not finished
          </span>
          <span className="ready-issues__meta t-ui-xs">
            {repoOf(claim.repositoryOwner, claim.repositoryName)} · claimed{" "}
            {formatInstant(claim.claimedAt)}
          </span>
        </div>
        <div className="ready-issues__row-actions">
          <button
            type="button"
            className="btn btn--default btn--sm"
            disabled={busy !== undefined}
            aria-busy={busy === "retry" || undefined}
            aria-label={`${busy === "retry" ? "Retrying" : "Retry"} claim of issue #${claim.issueNumber}`}
            onClick={() => void polling.retry(claim.issueNumber)}
          >
            {busy === "retry" ? "Retrying…" : "Retry"}
          </button>
        </div>
        {rowError(claim.issueNumber)}
      </li>
    );
  };

  const shadowRow = (row: GithubShadowTaskRow) => {
    const busy = rowBusy.get(row.issueNumber);
    const graduatable = row.status === "github_shadow" && !row.locked;
    return (
      <li
        key={`shadow:${row.taskId}`}
        className="ready-issues__row"
        data-testid={`shadow-task-${row.taskId}`}
      >
        <div className="ready-issues__row-main">
          <span className="ready-issues__title">{row.name}</span>
          <span className="ready-issues__meta t-ui-xs">
            {repoOf(row.repositoryOwner, row.repositoryName)} · #{row.issueNumber}
          </span>
          <span className="badge badge--accent">{shadowStatusText(row)}</span>
        </div>
        <div className="ready-issues__row-actions">
          <button
            type="button"
            className="ready-issues__link t-ui-xs"
            aria-label={`Open issue #${row.issueNumber} of task ${row.name} on GitHub`}
            title={row.issueUrl}
            onClick={() =>
              polling.openShadowIssue(row.taskId, row.issueUrl, row.issueNumber)
            }
          >
            Issue #{row.issueNumber} ↗
          </button>
          <button
            type="button"
            className="ready-issues__link t-ui-xs"
            aria-label={`Open task ${row.name}`}
            onClick={() => onOpenTask?.(row.taskId)}
          >
            Open task
          </button>
          {graduatable && (
            <button
              type="button"
              className="btn btn--primary btn--sm"
              disabled={busy !== undefined}
              aria-label={`Implement ${row.name} (#${row.issueNumber})`}
              onClick={() => polling.graduateShadow(row.taskId, row.name)}
            >
              <Icon.Graduate size={12} /> Implement
            </button>
          )}
        </div>
        {rowError(row.issueNumber)}
      </li>
    );
  };

  const showRows =
    state !== "unread" &&
    state !== "not-configured" &&
    state !== "configuration-error";

  return (
    <div className="ready-issues" data-testid="ready-issues">
      <div className="git__right-head">
        <span className="t-eyebrow">READY ISSUES</span>
        {view?.stale && (
          <span className="badge badge--warn" data-testid="ready-issues-stale">
            stale
          </span>
        )}
        <span className="spacer" />
        {refreshReason && !inFlight && (
          <span className="t-meta">{refreshReason}</span>
        )}
        <button
          type="button"
          className="btn btn--default btn--sm"
          disabled={!canRefresh || inFlight}
          aria-busy={inFlight || undefined}
          aria-label={
            inFlight
              ? "Refreshing ready issues"
              : refreshReason
                ? `Refresh ready issues (unavailable: ${refreshReason})`
                : "Refresh ready issues"
          }
          onClick={() => void polling.refresh()}
        >
          <Icon.Refresh size={12} /> {inFlight ? "Refreshing…" : "Refresh"}
        </button>
      </div>

      <div className="ready-issues__body" aria-live="polite">
        {polling.readError && (
          <p className="ready-issues__error t-ui-sm" role="alert">
            {polling.readError}
          </p>
        )}
        {polling.refreshError && (
          <p className="ready-issues__error t-ui-sm" role="alert">
            {polling.refreshError}
          </p>
        )}

        {state === "unread" && !polling.readError && (
          <p className="ready-issues__state t-ui-sm">Loading…</p>
        )}

        {state === "not-configured" && (
          <div className="ready-issues__state" data-testid="ready-issues-not-configured">
            <p className="t-ui-sm">
              Not configured: no GitHub Project is selected for polling.
            </p>
            {settingsRoute}
          </div>
        )}

        {state === "configuration-error" && view && (
          <div className="ready-issues__state" data-testid="ready-issues-config-error">
            <p className="ready-issues__error t-ui-sm" role="alert">
              {view.configuration.error ??
                githubPollingErrorMessage(view.configuration.errorCode ?? "")}
            </p>
            <p className="t-ui-sm">Polling is disabled until this is fixed.</p>
            {settingsRoute}
          </div>
        )}

        {showRows && view && (
          <>
            {/* GIT-FR-RUAH: the error of the failed poll, above the rows the
                last successful poll found. */}
            {view.stale && (
              <div className="ready-issues__stale" data-testid="ready-issues-stale-note">
                <p className="ready-issues__error t-ui-sm" role="alert">
                  {rateLimitMessage(view.lastErrorCode) ??
                    view.lastError ??
                    githubPollingErrorMessage(view.lastErrorCode ?? "")}
                </p>
                <p className="t-ui-xs t-muted">
                  {view.lastSuccessAt
                    ? `Stale: these rows are from the last successful poll, at ${formatInstant(view.lastSuccessAt)}.`
                    : "Stale: no poll has succeeded yet, so no ready issue is known."}
                </p>
              </div>
            )}

            {state === "loading" && (
              <p className="ready-issues__state t-ui-sm" aria-busy="true">
                Loading ready issues…
              </p>
            )}
            {state === "unpolled" && (
              <p className="ready-issues__state t-ui-sm">
                Not polled yet. Use Refresh to read the ready issues.
              </p>
            )}
            {state === "empty" && (
              <p className="ready-issues__state t-ui-sm" data-testid="ready-issues-empty">
                No ready issues. The last poll, at {formatInstant(view.lastSuccessAt)},
                found no unclaimed issue with Status “Ready”.
              </p>
            )}
            {state === "rows" && view.readyIssues.length === 0 && view.stale && view.lastSuccessAt && (
              <p className="ready-issues__state t-ui-sm">
                The last successful poll found no unclaimed issue. That result is
                stale.
              </p>
            )}

            {view.readyIssues.length > 0 && (
              <ul
                className="ready-issues__list"
                aria-label="Unclaimed ready issues"
                data-stale={view.stale || undefined}
              >
                {view.readyIssues.map(taskRow)}
              </ul>
            )}

            {view.pendingClaims.length > 0 && (
              <>
                <div className="git__section-head">Unfinished claims</div>
                <ul className="ready-issues__list" aria-label="Unfinished claims">
                  {view.pendingClaims.map(pendingRow)}
                </ul>
              </>
            )}

            {view.shadows.length > 0 && (
              <>
                <div className="git__section-head">Claimed tasks</div>
                <ul className="ready-issues__list" aria-label="Claimed tasks">
                  {view.shadows.map(shadowRow)}
                </ul>
              </>
            )}
          </>
        )}
      </div>
    </div>
  );
}
