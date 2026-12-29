/** The step **Old text** (`DRV-drift-review.md` DRV-FR-ZACW to DRV-FR-QITE). */
import { useId } from "react";

import { decideDifferences, leaveDriftSet, openDriftRow, questionDifference, rowsToAnswer, type DriftView } from "../../state/driftChecks";
import type { DriftDifference } from "../../types";
import { Icon } from "../icons";
import { Edits, Link, Refusal, ShowSays } from "./parts";
import { decisionWords, doneWords, updateWords, workWords } from "./words";

export function OldTextRows({ id, view, rows, onShowFile }: { id: string; view: DriftView; rows: readonly DriftDifference[]; onShowFile: (path: string) => void }) {
  return (
    <ul className="drift-rows">
      {rows.map((d) => (
        <Row key={d.id} id={id} view={view} difference={d} onShowFile={onShowFile} />
      ))}
    </ul>
  );
}

function Row({ id, view, difference, onShowFile }: { id: string; view: DriftView; difference: DriftDifference; onShowFile: (path: string) => void }) {
  const body = useId();
  const isMoved = difference.kind !== "old_text";
  const isOpen = view.openId === difference.id;
  const refusal = view.refused.get(difference.id);
  return (
    <li data-testid="drift-row" data-moved={isMoved || undefined}>
      <button type="button" className="drift-row" aria-expanded={isOpen} aria-controls={isOpen ? body : undefined} onClick={() => openDriftRow(id, isOpen ? null : difference.id)}>
        <b>{difference.statement}</b>
        <small>{isMoved ? "Moved to Your call" : decisionWords(difference)}</small>
        <Icon.Caret size={14} aria-hidden="true" />
      </button>
      {!isMoved && refusal && <Refusal difference={difference} refusal={refusal} onShowFile={onShowFile} />}
      {isOpen && (
        <div className="drift-row__in" id={body}>
          <Edits edits={difference.answers.built.edits} />
          <ShowSays
            sides={difference.sides}
            beside={
              !isMoved && (
                <Link disabled={view.isBusy} onClick={() => void questionDifference(id, difference.id)}>
                  This is not right
                </Link>
              )
            }
          />
        </div>
      )}
    </li>
  );
}

export function OldTextActs({ id, view }: { id: string; view: DriftView }) {
  const rows = rowsToAnswer(view);
  if (rows.length === 0) {
    return (
      <button type="button" className="btn btn--primary" onClick={() => leaveDriftSet(id)}>
        Continue
      </button>
    );
  }
  return (
    <>
      <button
        type="button"
        className="btn btn--primary"
        disabled={view.isBusy}
        onClick={() => void decideDifferences(id, rows.map((difference) => ({ difference, answer: "built" })), doneWords)}
      >
        {updateWords(rows)}
      </button>
      <span className="drift__note">You can undo it. {workWords(rows)}</span>
    </>
  );
}
