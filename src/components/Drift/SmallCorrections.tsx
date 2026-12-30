/**
 * The step **Small corrections** (`DRV-drift-review.md` DRV-FR-IYWP to
 * DRV-FR-AOIG). It is the lightest one: a list to look through, and one act.
 */
import { useId } from "react";

import { decideDifferences, openDriftRow, questionDifference, rowsToAnswer, type DriftView } from "../../state/driftChecks";
import { bestOf } from "../../state/driftRules";
import type { DriftDifference } from "../../types";
import { Answer, ContinueAct, Link, RowHead, Says, TextState } from "./parts";
import { correctionWords, doneWords } from "./words";

export function SmallRows({ id, view, rows, onShowFile }: { id: string; view: DriftView; rows: readonly DriftDifference[]; onShowFile: (path: string) => void }) {
  return (
    <ul className="drift-rows" data-light>
      {rows.map((d) => (
        <Row key={d.id} id={id} view={view} difference={d} onShowFile={onShowFile} />
      ))}
    </ul>
  );
}

function Row({ id, view, difference, onShowFile }: { id: string; view: DriftView; difference: DriftDifference; onShowFile: (path: string) => void }) {
  const body = useId();
  const isMoved = difference.kind !== "small";
  const isOpen = view.openId === difference.id;
  const best = bestOf(difference);
  const other = best === "built" ? "design" : "built";
  return (
    <li data-testid="drift-row" data-moved={isMoved || undefined}>
      <RowHead difference={difference} words={isMoved ? "Moved to Your call" : difference.answers[best].label} isOpen={isOpen} controls={body} onToggle={(row) => openDriftRow(id, row)} />
      {!isMoved && <TextState id={id} difference={difference} refusal={view.refused.get(difference.id)} isFresh={view.fresh.has(difference.id)} isBusy={view.isBusy} onShowFile={onShowFile} />}
      {isOpen && (
        <div className="drift-row__in" id={body}>
          {/* A level that says nothing has no quote, and the design says nothing about each of these. */}
          <Says sides={difference.sides.filter((side) => side.quote !== null)} />
          {!isMoved && (
            <>
              <Answer answer={difference.answers[other]} disabled={view.isBusy || difference.rewriting} onClick={() => void decideDifferences(id, [{ difference, answer: other }], doneWords)} />
              <Link disabled={view.isBusy} onClick={() => void questionDifference(id, difference.id)}>
                This is not right
              </Link>
            </>
          )}
        </div>
      )}
    </li>
  );
}

export function SmallActs({ id, view }: { id: string; view: DriftView }) {
  const rows = rowsToAnswer(view);
  if (rows.length === 0) return <ContinueAct id={id} />;
  return (
    <>
      <button
        type="button"
        className="btn btn--primary"
        disabled={view.isBusy}
        onClick={() => void decideDifferences(id, rows.map((difference) => ({ difference, answer: bestOf(difference) })), doneWords)}
      >
        {rows.length === 1 ? "Take this one" : `Take these ${rows.length}`}
      </button>
      <span className="drift__note">{correctionWords(rows)}</span>
    </>
  );
}
