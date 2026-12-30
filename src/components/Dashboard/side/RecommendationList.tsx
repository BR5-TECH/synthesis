/**
 * The recommendation list of the decision inbox (`INB-decision-inbox.md`
 * INB-FR-FGTX, INB-FR-CCXN, INB-FR-EHLV): each small decision with the answer
 * that is recommended, all selected. The author clears the exceptions and
 * accepts the rest in one step.
 */
import { useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../../state/factoryErrors";
import { settleDestination, type PlacedEdits } from "../../../state/editDestinations";
import { showFactoryDone } from "../../../state/factoryToasts";
import { DestinationLine } from "../../EditRedirect";
import { Modal } from "../../TasksPanelParts";
import { KIND_LOOK, type RecommendedItem } from "./waitsModel";

/** INB-FR-BSWG: the edits of the row of an HLD hunk, where its answer writes them. */
const editsOf = ({ kind, title, proposalRef, recommendation, waitingCount }: RecommendedItem): PlacedEdits | null =>
  kind === "hld_hunk" && proposalRef && recommendation.answer === "accept"
    ? { proposalId: proposalRef.id, fileName: title.split("/").pop() ?? title, count: Math.max(1, waitingCount) }
    : null;

const ANSWER_WORDS = { accept: "Accept", dismiss: "Dismiss" } as const;

export function RecommendationList({
  items,
  returnFocus,
  onOpen,
  onClose,
}: {
  /** The rows as they were when the author opened the list. */
  items: readonly RecommendedItem[];
  returnFocus: HTMLElement | null;
  onOpen: (item: RecommendedItem) => void;
  onClose: () => void;
}) {
  const [rows, setRows] = useState(items);
  const [cleared, setCleared] = useState<ReadonlySet<string>>(new Set());
  const [refusals, setRefusals] = useState<ReadonlyMap<string, string>>(new Map());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const chosen = rows.filter((row) => !cleared.has(row.id));

  const toggle = (id: string) =>
    setCleared((held) => {
      const next = new Set(held);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const accept = async () => {
    if (busy || chosen.length === 0) return;
    setBusy(true);
    setError(null);
    try {
      // INB-FR-BSWG: an HLD edit needs its place first. A cancel leaves its row alone.
      const ready: RecommendedItem[] = [];
      for (const row of chosen) {
        const edits = editsOf(row);
        if (edits === null || (await settleDestination(edits))) ready.push(row);
      }
      if (ready.length === 0) return setBusy(false);
      const answers = await api.acceptInboxRecommendations(
        ready.map(({ id, recommendation: { answer, basis } }) => ({ id, answer, basis })),
      );
      const refused = new Map(
        answers.filter((a) => a.result === "refused").map((a) => [a.id, a.error ? factoryErrorMessage(a.error) : "Not applied."]),
      );
      const applied = answers.length - refused.size;
      logInfo(["frontend"], "inbox recommendations accepted", { applied, refused: refused.size });
      if (applied > 0) showFactoryDone(`${applied} ${applied === 1 ? "recommendation" : "recommendations"} applied`);
      if (refused.size === 0 && ready.length === chosen.length) return onClose();
      // INB-FR-CCXN: what was refused stays, and so does what the author cleared.
      const done = new Set(answers.filter((a) => a.result === "applied").map((a) => a.id));
      setRows((held) => held.filter((row) => !done.has(row.id)));
      setRefusals(refused);
    } catch (e) {
      logWarn(["frontend"], "inbox recommendations refused", { code: factoryErrorCode(e) });
      setError(factoryErrorMessage(e));
    }
    setBusy(false);
  };

  return (
    <Modal label="Recommendations" className="fac-rec" onClose={onClose} returnFocus={returnFocus}>
      <div className="modal__head">
        <h2 className="modal__title">Recommendations</h2>
      </div>
      <div className="modal__body fac-rec__body">
        <p className="fac-dialog__lead">Clear what you want to decide on its own.</p>
        <ul className="fac-rec__rows">
          {rows.map((row) => {
            const refusal = refusals.get(row.id);
            const edits = editsOf(row);
            return (
              <li key={row.id} className="fac-rec__row" data-testid={`recommendation-${row.id}`}>
                <label className="fac-rec__pick">
                  <input type="checkbox" checked={!cleared.has(row.id)} disabled={busy} onChange={() => toggle(row.id)} />
                  <span className="fac-rec__text">
                    <span className="fac-rec__title">
                      <span className="badge">{KIND_LOOK[row.kind].badge}</span> {row.title}
                    </span>
                    <span className="fac-rec__reason">
                      <strong>{ANSWER_WORDS[row.recommendation.answer]}</strong> · {row.recommendation.reason}
                    </span>
                  </span>
                </label>
                <button
                  type="button"
                  className="btn btn--ghost btn--sm"
                  aria-label={`Open ${row.title}`}
                  disabled={busy}
                  onClick={() => onOpen(row)}
                >
                  Open
                </button>
                {edits && <DestinationLine edits={edits} disabled={busy} />}
                {refusal && (
                  <p className="fac-dialog__error fac-rec__refusal" role="alert">
                    {refusal}
                  </p>
                )}
              </li>
            );
          })}
        </ul>
        {error && (
          <p className="fac-dialog__error" role="alert">
            {error}
          </p>
        )}
      </div>
      <div className="modal__actions">
        <button type="button" className="btn btn--ghost" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="btn btn--primary" disabled={busy || chosen.length === 0} onClick={(event) => {
            event.currentTarget.focus();
            void accept();
          }}>
          Accept {chosen.length}
        </button>
      </div>
    </Modal>
  );
}
