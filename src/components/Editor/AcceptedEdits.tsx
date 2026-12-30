/**
 * PCR-FR-DMKE: the last acceptance at the foot of the document column, with the
 * way to take it back.
 */
import { useState } from "react";

import type { LandedAt } from "../../types";
import { undoMessage } from "../TaskDiscussion/messages";

export function AcceptedEdits({
  count,
  landed = null,
  onOpen = null,
  onUndo,
}: {
  count: number;
  /** PCR-FR-ZSVJ: where the edits are, where that is not the active worktree. */
  landed?: LandedAt | null;
  /** Open the file there, where a tab can show it. */
  onOpen?: (() => void) | null;
  /** Rejects with the typed refusal. Nothing was written then. */
  onUndo: () => Promise<void>;
}) {
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const undo = () => {
    setBusy(true);
    setRefusal(null);
    onUndo()
      .catch((error: unknown) => setRefusal(undoMessage(String(error))))
      .finally(() => setBusy(false));
  };
  return (
    <div className="dds-accepted" role="region" aria-label="Accepted edits" data-testid="accepted-edits">
      <div className="dds-accepted__row">
        <p className="dds-accepted__words t-ui-xs" role="status">
          {landed?.destination.kind === "task_start" ? (
            <>
              {count === 1 ? "1 edit goes in with " : `${count} edits go in with `}
              <b>{landed.name}</b>, when it starts
            </>
          ) : (
            <>
              {count === 1 ? "1 edit accepted" : `${count} edits accepted`}
              {landed && (
                <>
                  {" "}
                  on <b>{landed.name}</b>
                </>
              )}
            </>
          )}
        </p>
        {onOpen && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={onOpen}>
            Open
          </button>
        )}
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={undo}>
          Undo
        </button>
      </div>
      {refusal !== null && (
        <p className="dds-accepted__refusal t-ui-xs" role="alert">
          {refusal}
        </p>
      )}
    </div>
  );
}
