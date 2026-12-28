import { useEffect, useRef } from "react";

/**
 * HVW-FR-06: the confirmation of a restore. A restore makes a commit on the
 * branch of the author, so only **Restore** starts it.
 */
export function RestoreConfirm({
  path,
  version,
  branch,
  onSettle,
}: {
  path: string;
  version: string;
  branch: string;
  onSettle: (confirmed: boolean) => void;
}) {
  const surfaceRef = useRef<HTMLDivElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  useEffect(() => cancelRef.current?.focus(), []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      onSettle(false);
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, [onSettle]);
  return (
    <div
      className="scrim"
      onMouseDown={(e) => {
        if (!surfaceRef.current?.contains(e.target as Node)) onSettle(false);
      }}
    >
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="restore-confirm-title"
        aria-describedby="restore-confirm-text"
        ref={surfaceRef}
      >
        <div className="modal__head">
          <h2 id="restore-confirm-title" className="modal__title">
            Restore version {version}?
          </h2>
        </div>
        <div className="modal__body">
          <p id="restore-confirm-text">
            <code>{path}</code> gets the content of version {version}. Synthesis makes one new
            commit on <code>{branch}</code> with this file only. The present content stays in the
            history.
          </p>
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--sm" ref={cancelRef} onClick={() => onSettle(false)}>
            Cancel
          </button>
          <button type="button" className="btn btn--sm btn--primary" onClick={() => onSettle(true)}>
            Restore
          </button>
        </div>
      </div>
    </div>
  );
}
