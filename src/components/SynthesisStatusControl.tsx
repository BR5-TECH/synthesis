import { useEffect, useRef, useState } from "react";
import {
  removeOldSynthesisCopies,
  retrySynthesisSync,
  shareDrafts,
  startSynthesisMigration,
} from "../api";
import { useSynthesisStatus } from "../hooks/useSynthesisStatus";
import { logError } from "../logging";
import { showConflicts } from "../state/conflictRoutes";
import { showToast } from "../state/toasts";
import { ConflictsSummary } from "./Conflicts/ConflictsSummary";
import {
  synthesisAttemptTime,
  synthesisHeldDraftsWords,
  synthesisMigrationWords,
  synthesisOldCopiesWords,
  synthesisReasonWords,
  synthesisRemovalBranchWords,
  synthesisStatusText,
  synthesisSyncWords,
} from "../state/synthesisStatusText";
import type { SynthesisStatus } from "../types";

/**
 * The top chrome's synthesis status control (`SSC-synthesis-status-chrome.md`):
 * one quiet text button that tells the author how the `synthesis` branch is
 * doing, and a details panel with the blocker, the reason, and the retry. It is
 * not in the page while its text is empty (SSC-FR-AXMD).
 */

interface SynthesisStatusControlProps {
  /**
   * SNV-FR-56: the panel is a floating overlay, so its open state may be the
   * shell's. Without these props the control holds it.
   */
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** SNV-FR-56: closes every other floating overlay before this one opens. */
  onOverlayOpening?: () => void;
}

type Action = "migration" | "sync" | "removal" | "share";

export function SynthesisStatusControl({
  open: openProp,
  onOpenChange,
  onOverlayOpening,
}: SynthesisStatusControlProps) {
  const { status, begin } = useSynthesisStatus();
  const [ownOpen, setOwnOpen] = useState(false);
  const open = openProp ?? ownOpen;
  const setOpen = onOpenChange ?? setOwnOpen;
  const [busy, setBusy] = useState<Action | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const buttonRef = useRef<HTMLButtonElement | null>(null);

  const text = synthesisStatusText(status);

  // The panel never outlives the control: with no text there is nothing to
  // open from, so an open state that the shell holds is closed.
  useEffect(() => {
    if (text === "" && open) setOpen(false);
  }, [text, open, setOpen]);

  // SSC-FR-KDZY: an outside pointer-down closes the panel, and so does Escape,
  // which returns the focus to the button.
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      setOpen(false);
      buttonRef.current?.focus();
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open, setOpen]);

  if (status === null || text === "") return null;

  /** Close by a button of the panel, which goes with it. */
  const close = () => {
    setOpen(false);
    buttonRef.current?.focus();
  };
  const toggle = () => {
    if (!open) onOverlayOpening?.();
    setOpen(!open);
  };

  const run = async (
    action: Action,
    call: () => Promise<SynthesisStatus>,
    failure: string,
  ) => {
    setBusy(action);
    const apply = begin();
    try {
      apply(await call());
    } catch {
      // The failure is an outcome of the author's action (NTF-FR-TSRL).
      logError(["frontend", "backend"], failure, { action });
      showToast({
        key: `synthesis-status-${action}`,
        level: "Error",
        title: failure,
        body: "",
        address: null,
      });
    } finally {
      setBusy(null);
    }
  };

  const { migration, sync } = status;
  const blocked = migration.state === "blocked" && migration.blocker !== undefined;
  const oldCopies = migration.oldCopies;
  const held = sync.heldDrafts ?? 0;
  const conflicts = migration.state === "running" || blocked ? 0 : (sync.conflicts ?? 0);
  const notices = conflicts > 0 || migration.state === "running" || blocked ? 0 : (sync.notices ?? 0);
  const attempt = synthesisAttemptTime(sync.lastAttemptAt);
  const canRetry =
    sync.state === "failed" ||
    sync.state === "pending" ||
    sync.state === "pushing";

  return (
    <div ref={rootRef} className="synthesis-status" data-testid="chrome-synthesis-status">
      {/* SSC-FR-DLFI: a polite live region. A change of the text is announced
          once, and nothing here moves the focus. */}
      <span role="status" aria-live="polite" aria-atomic="true">
        <button
          ref={buttonRef}
          type="button"
          className="btn btn--ghost btn--sm synthesis-status__button"
          aria-haspopup="dialog"
          aria-expanded={open}
          title={text}
          data-conflicts={conflicts > 0 || undefined}
          onClick={toggle}
        >
          <span className="synthesis-status__text">{text}</span>
        </button>
      </span>

      {open && (
        <div
          className="card synthesis-status__panel"
          role="dialog"
          aria-label="Synthesis branch status"
          data-testid="synthesis-status-panel"
          data-floating-overlay=""
        >
          {conflicts > 0 ? (
            <ConflictsSummary onDone={close} />
          ) : (
            <p className="t-ui-sm synthesis-status__line">{text}</p>
          )}
          {notices > 0 && (
            <>
              <p className="t-ui-sm synthesis-status__line">Somebody else decided about something that you shared.</p>
              <div className="synthesis-status__actions">
                <button
                  type="button"
                  className="btn btn--sm"
                  onClick={() => {
                    close();
                    showConflicts();
                  }}
                >
                  See what changed
                </button>
              </div>
            </>
          )}

          <p className="t-ui-sm t-muted synthesis-status__line">
            {synthesisMigrationWords(migration.state)}
            {migration.step ? `: ${migration.step}` : ""}
          </p>
          {blocked && migration.blocker && (
            <>
              <p className="t-ui-sm synthesis-status__line">{migration.blocker.message}</p>
              <p className="t-ui-sm synthesis-status__line">{migration.blocker.action}</p>
              <div className="synthesis-status__actions">
                <button
                  type="button"
                  className="btn btn--sm"
                  disabled={busy === "migration"}
                  onClick={() =>
                    void run(
                      "migration",
                      startSynthesisMigration,
                      "The move to the synthesis branch could not start",
                    )
                  }
                >
                  Try again
                </button>
              </div>
            </>
          )}

          <p className="t-ui-sm t-muted synthesis-status__line">
            {synthesisSyncWords(sync.state)}
          </p>
          {sync.reason && (
            <p className="t-ui-sm synthesis-status__line">
              {synthesisReasonWords(sync.reason)}
            </p>
          )}
          {(sync.pendingCommits > 0 || attempt !== null) && (
            <p className="t-ui-sm t-muted synthesis-status__line">
              {sync.pendingCommits > 0
                ? `${sync.pendingCommits} ${sync.pendingCommits === 1 ? "change" : "changes"} not pushed.`
                : ""}
              {sync.pendingCommits > 0 && attempt !== null ? " " : ""}
              {attempt !== null ? `Last attempt ${attempt}` : ""}
            </p>
          )}
          {canRetry && (
            <div className="synthesis-status__actions">
              <button
                type="button"
                className="btn btn--sm"
                disabled={sync.state === "pushing" || busy === "sync"}
                onClick={() =>
                  void run("sync", retrySynthesisSync, "The push of drafts could not start")
                }
              >
                Retry now
              </button>
            </div>
          )}

          {held > 0 && (
            <>
              <p className="t-ui-sm synthesis-status__line">
                {synthesisHeldDraftsWords(held)}
              </p>
              <div className="synthesis-status__actions">
                <button
                  type="button"
                  className="btn btn--sm"
                  disabled={busy === "share"}
                  onClick={() =>
                    void run("share", shareDrafts, "The drafts could not be shared")
                  }
                >
                  Share drafts
                </button>
              </div>
            </>
          )}

          {oldCopies && (
            <p className="t-ui-sm synthesis-status__line">
              {synthesisOldCopiesWords(oldCopies)}
            </p>
          )}
          {oldCopies?.branch && (
            <p className="t-ui-sm synthesis-status__line">
              {synthesisRemovalBranchWords(oldCopies.branch)}
            </p>
          )}
          {oldCopies && !oldCopies.branch && (
            <div className="synthesis-status__actions">
              <button
                type="button"
                className="btn btn--sm"
                disabled={busy === "removal"}
                onClick={() =>
                  void run(
                    "removal",
                    removeOldSynthesisCopies,
                    "The removal branch could not be made",
                  )
                }
              >
                Make a removal branch
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
