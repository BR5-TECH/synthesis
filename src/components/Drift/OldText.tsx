/** The step **Old text** (`DRV-drift-review.md` DRV-FR-ZACW to DRV-FR-QITE). */
import { useId } from "react";

import { decideDifferences, openDriftRow, questionDifference, rowsToAnswer, type DriftView } from "../../state/driftChecks";
import type { DriftDifference } from "../../types";
import { ContinueAct, Edits, Link, RowHead, ShowSays, TextState } from "./parts";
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
  return (
    <li data-testid="drift-row" data-moved={isMoved || undefined}>
      <RowHead difference={difference} words={isMoved ? "Moved to Your call" : decisionWords(difference)} isOpen={isOpen} controls={body} onToggle={(row) => openDriftRow(id, row)} />
      {!isMoved && <TextState id={id} difference={difference} refusal={view.refused.get(difference.id)} isFresh={view.fresh.has(difference.id)} isBusy={view.isBusy} onShowFile={onShowFile} />}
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
  if (rows.length === 0) return <ContinueAct id={id} />;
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
