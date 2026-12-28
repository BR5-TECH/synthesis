import { useRef } from "react";

import { FocusTrapDialog } from "../FocusTrapDialog";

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
  const cancelRef = useRef<HTMLButtonElement>(null);
  return (
    <div
      className="scrim"
      onMouseDown={(e) => {
        if (e.target !== e.currentTarget) return;
        // The press would take the focus from the control that gets it back.
        e.preventDefault();
        onSettle(false);
      }}
    >
      <FocusTrapDialog
        className="modal"
        aria-labelledby="restore-confirm-title"
        aria-describedby="restore-confirm-text"
        initialFocus={() => cancelRef.current}
        onClose={() => onSettle(false)}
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
      </FocusTrapDialog>
    </div>
  );
}
