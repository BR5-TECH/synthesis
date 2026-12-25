/**
 * WQU-FR-TSFA / WQU-FR-IURY / WQU-FR-OPQG: the row of one ad-hoc item. It shows
 * `AH-<n>` in monospace, the name, the mark `off-HLD`, and the status chip. It
 * has no drag and no keyboard move, and it accepts no drop. Its chip opens the
 * surface of its status. A row in the approval state `scope_changed` offers
 * **Approve again**.
 */
import { useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { factoryErrorCode } from "../../state/factoryErrors";
import type { FactoryRoute } from "../../state/factoryRoutes";
import { showFactoryDone, showFactoryRefusal } from "../../state/factoryToasts";
import { adhocRoute, needsStart, type AdhocRow as AdhocRowModel } from "./queueModel";
import { ReleaseHold } from "./ReleaseHold";

interface Props {
  row: AdhocRowModel;
  /** The plan revision of the shown answer (WQU-FR-OPQG). */
  planRevision: string;
  onRoute: (route: FactoryRoute) => void;
  /** Open the batch decision for this one item (WQU-FR-QVED). */
  onStart: (itemId: string) => void;
  onReload: () => void;
}

export function AdhocRow({ row, planRevision, onRoute, onStart, onReload }: Props) {
  const [busy, setBusy] = useState(false);
  const { chip } = row;
  const route = adhocRoute(chip);

  // WQU-FR-OPQG: the approval takes the plan revision of the shown answer.
  const approveAgain = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await api.approveFactoryItem(row.itemId, planRevision);
      logInfo(["frontend"], "ad-hoc item approved again", { itemId: row.itemId, outcome: "approved" });
      showFactoryDone("Approved again");
    } catch (e) {
      logWarn(["frontend"], "ad-hoc item approval refused", { itemId: row.itemId, outcome: factoryErrorCode(e) });
      showFactoryRefusal("Not approved", e);
    } finally {
      setBusy(false);
      onReload();
    }
  };

  return (
    <div role="group" className="fac-lane" data-testid={`queue-adhoc-${row.itemId}`} data-kind="adhoc" aria-label={row.name}>
      <span className="fac-lane__ids">{row.itemId}</span>
      <span className="fac-lane__name" title={row.name}>
        {row.name}
      </span>
      <span className="badge badge--warn">off-HLD</span>
      {row.scopeChanged && <span className="badge badge--warn">scope changed</span>}
      <span className="fac-lane__chips">
        {route ? (
          <button
            type="button"
            className="fac-chip"
            data-tone={chip.tone ?? undefined}
            data-testid={`queue-chip-${row.itemId}`}
            onClick={() => onRoute(route)}
          >
            {chip.word}
          </button>
        ) : (
          <span className="fac-chip" data-tone={chip.tone ?? undefined} data-testid={`queue-chip-${row.itemId}`}>
            {chip.word}
          </span>
        )}
        {row.scopeChanged && (
          <button
            type="button"
            className="btn btn--sm"
            disabled={busy}
            data-testid={`queue-adhoc-approve-${row.itemId}`}
            title={`Approve ${row.name} again`}
            onClick={() => void approveAgain()}
          >
            Approve again
          </button>
        )}
        {chip.item.heldBy === "maintainer" && <ReleaseHold itemId={row.itemId} name={row.name} onState={onReload} />}
        {needsStart(chip.item) && (
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            data-testid={`queue-chip-start-${row.itemId}`}
            aria-label={`Start ${row.name}`}
            onClick={() => onStart(row.itemId)}
          >
            Start
          </button>
        )}
      </span>
    </div>
  );
}
