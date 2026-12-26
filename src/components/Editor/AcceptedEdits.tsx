/**
 * PCR-FR-DMKE: the last acceptance at the foot of the document column, with the
 * way to take it back.
 */
import { useState } from "react";

import { undoMessage } from "../DraftDiscussion/messages";

export function AcceptedEdits({
  count,
  onUndo,
}: {
  count: number;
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
          {count === 1 ? "1 edit accepted" : `${count} edits accepted`}
        </p>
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
