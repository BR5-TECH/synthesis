/**
 * The update from main window
 * (`../../specifications/ui/UFM-update-from-main.md` UFM-FR-QNZL .. UFM-FR-TJBK).
 *
 * It refreshes, reads what the remote default branch holds that the branch of
 * its worktree lacks, and offers a merge or a rebase at the tips it shows. The
 * choice runs as one transfer of the window (GIT-FR-QMYB), the window closes,
 * and the outcome shows as a toast (NTF-FR-UPZA).
 *
 * It is a floating overlay of the main window and is mutually exclusive with the
 * others (SNV-FR-56), so the shell mounts it.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../api";
import { useGitTransfer } from "../hooks/useGitTransfer";
import { FocusTrapDialog } from "./FocusTrapDialog";
import { Icon } from "./icons";
import { logInfo, logWarn } from "../logging";
import { runRefresh } from "../state/defaultBranchRefresh";
import {
  errorCode,
  showUpdateFailure,
  showUpdateOutcome,
  updateErrorText,
} from "../state/updateFromMain";
import type { DefaultBranchUpdate, PullStrategy } from "../types";

export interface UpdateFromMainWindowProps {
  /** UFM-FR-QNZL: the worktree the window is open for. */
  worktreePath: string;
  onClose: () => void;
  /** NTF-FR-UPZA: the route to the run that reconciles a conflict. */
  onOpenRun: (runId: string) => void;
}

type Read =
  | { kind: "reading" }
  | { kind: "read"; update: DefaultBranchUpdate; remoteReached: boolean }
  | { kind: "failed"; message: string };

const short = (tip: string) => tip.slice(0, 7);
const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

export function UpdateFromMainWindow({
  worktreePath,
  onClose,
  onOpenRun,
}: UpdateFromMainWindowProps) {
  const transfer = useGitTransfer();
  const [read, setRead] = useState<Read>({ kind: "reading" });
  const mergeRef = useRef<HTMLButtonElement>(null);
  const rebaseRef = useRef<HTMLButtonElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);

  // UFM-FR-QQEU / UFM-FR-YNZO: refresh first, then read from local refs. A
  // remote that was not reached does not stop the read.
  useEffect(() => {
    let live = true;
    void (async () => {
      const refreshed = await runRefresh("update window");
      const remoteReached = refreshed?.remoteState === "refreshed";
      try {
        const update = await api.getDefaultBranchUpdate(worktreePath);
        if (live) setRead({ kind: "read", update, remoteReached });
      } catch (e) {
        const raw = e instanceof Error ? e.message : String(e);
        logWarn(["frontend"], "update from main read failed", { error: errorCode(raw) });
        if (live) setRead({ kind: "failed", message: updateErrorText(raw, "the default branch") });
      }
    })();
    return () => {
      live = false;
    };
  }, [worktreePath]);

  // UFM-FR-RODI: the initial focus follows what the branch is.
  const update = read.kind === "read" ? read.update : null;
  useEffect(() => {
    if (read.kind === "reading") return;
    if (!update || update.behind === 0) {
      closeRef.current?.focus();
      return;
    }
    if (!update.hasUpstream && update.rebaseAllowed) rebaseRef.current?.focus();
    else mergeRef.current?.focus();
  }, [read.kind, update]);

  const choose = async (strategy: PullStrategy) => {
    if (!update) return;
    const context = {
      branch: update.branch,
      defaultBranch: update.defaultBranch,
      strategy,
    };
    logInfo(["frontend"], "update from main chosen", { strategy, behind: update.behind });
    // UFM-FR-TSTV: the window closes, and the outcome is a toast.
    onClose();
    const call = await transfer.updateFromDefaultBranch(
      update.worktreePath,
      strategy,
      update.localTip,
      update.defaultTip,
    );
    if (call.ok) {
      logInfo(["frontend"], "update from main returned", { state: call.outcome.state });
      showUpdateOutcome(call.outcome, context, onOpenRun);
      return;
    }
    logWarn(["frontend"], "update from main did not run", { cause: call.cause });
    showUpdateFailure(
      call.cause === "busy"
        ? "A push, a pull or an update is already running. Wait for it to end, then try again."
        : `The update did not run: ${call.error}`,
    );
  };

  const busy = read.kind === "reading";
  const upToDate = update !== null && update.behind === 0;
  const shown = update?.missingCommits ?? [];
  const rest = update ? Math.max(0, update.behind - shown.length) : 0;
  const defaultBranch = update?.defaultBranch ?? "main";

  return (
    <div
      className="scrim"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      {/* UFM-FR-QNZL: a modal window. Escape and its own close control dismiss
          it, focus stays inside it, and goes back where it was on close. */}
      <FocusTrapDialog
        onClose={onClose}
        className="modal update-from-main"
        aria-labelledby="update-from-main-title"
        aria-busy={busy}
        data-testid="update-from-main-window"
      >
        <div className="modal__head">
          <h2 id="update-from-main-title" className="modal__title">
            {update
              ? `Update ${update.branch} from ${update.defaultBranch}`
              : "Update from the default branch"}
          </h2>
          <button
            type="button"
            className="btn btn--ghost btn--icon btn--sm"
            aria-label="Close"
            data-testid="update-from-main-dismiss"
            onClick={onClose}
          >
            <Icon.X size={12} />
          </button>
        </div>
        <div className="modal__body">
          {busy && (
            <p role="status" data-testid="update-from-main-busy">
              Fetching…
            </p>
          )}
          {read.kind === "failed" && (
            <p role="alert" data-testid="update-from-main-error">
              {read.message}
            </p>
          )}
          {read.kind === "read" && !read.remoteReached && (
            <p className="t-muted" data-testid="update-from-main-offline">
              The remote was not reached. The commits are as of the last fetch.
            </p>
          )}
          {update && (
            <>
              <p data-testid="update-from-main-summary">
                {update.defaultRef} at{" "}
                <code title={update.defaultTip}>{short(update.defaultTip)}</code>
                {" · "}
                {upToDate
                  ? `${update.branch} is up to date with ${update.defaultRef}.`
                  : `${plural(update.behind, "commit")} to bring in · ${update.branch} holds ${plural(update.ahead, "commit")} of its own`}
              </p>
              {!upToDate && (
                <ul className="update-from-main__commits" data-testid="update-from-main-commits">
                  {shown.map((commit) => (
                    <li key={commit.revision} title={commit.revision}>
                      <code>{short(commit.revision)}</code>
                      <span className="update-from-main__summary">{commit.summary}</span>
                      <span className="t-muted update-from-main__author">{commit.author}</span>
                    </li>
                  ))}
                  {rest > 0 && <li className="t-muted">and {rest} more</li>}
                </ul>
              )}
              {!upToDate && !update.rebaseAllowed && (
                <p className="t-muted" id="update-from-main-rebase-reason" data-testid="update-from-main-rebase-reason">
                  A rebase would rewrite commits that are already on the remote. Merge keeps them.
                </p>
              )}
            </>
          )}
        </div>
        <div className="modal__actions">
          {update && !upToDate ? (
            <>
              <button className="btn btn--sm" onClick={onClose} data-testid="update-from-main-cancel">
                Cancel
              </button>
              <button
                ref={rebaseRef}
                className="btn btn--sm btn--default"
                disabled={!update.rebaseAllowed || transfer.running}
                aria-describedby={update.rebaseAllowed ? undefined : "update-from-main-rebase-reason"}
                data-testid="update-from-main-rebase"
                onClick={() => void choose("rebase")}
              >
                Rebase branch onto {defaultBranch}
              </button>
              <button
                ref={mergeRef}
                className="btn btn--sm btn--primary"
                disabled={transfer.running}
                data-testid="update-from-main-merge"
                onClick={() => void choose("merge")}
              >
                Merge {defaultBranch} into branch
              </button>
            </>
          ) : (
            <button
              ref={closeRef}
              className="btn btn--sm btn--primary"
              onClick={onClose}
              data-testid="update-from-main-close"
            >
              Close
            </button>
          )}
        </div>
      </FocusTrapDialog>
    </div>
  );
}
