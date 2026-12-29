/** The step **Missing work** (`DRV-drift-review.md` DRV-FR-GNRR, DRV-FR-UKJH). */
import { useId, type KeyboardEvent } from "react";

import { chooseDrift, decideDifferences, openDriftRow, rowsToAnswer, type DriftView } from "../../state/driftChecks";
import { firstChoice } from "../../state/driftRules";
import type { DriftDecision, DriftDifference } from "../../types";
import { Refusal, Says } from "./parts";
import { choiceWords, doneWords } from "./words";

const CHOICES: readonly { answer: DriftDecision; label: string }[] = [
  { answer: "design", label: "Build" },
  { answer: "built", label: "Drop" },
  { answer: "later", label: "Later" },
];

const choiceOf = (view: DriftView, d: DriftDifference): DriftDecision => view.choices.get(d.id) ?? firstChoice(d);

export function MissingWorkRows({ id, view, rows, onShowFile }: { id: string; view: DriftView; rows: readonly DriftDifference[]; onShowFile: (path: string) => void }) {
  return (
    <ul className="drift-rows">
      {rows.map((d) => (
        <Row key={d.id} id={id} view={view} difference={d} onShowFile={onShowFile} />
      ))}
    </ul>
  );
}

function Row({ id, view, difference, onShowFile }: { id: string; view: DriftView; difference: DriftDifference; onShowFile: (path: string) => void }) {
  const name = useId();
  const isOpen = view.openId === difference.id;
  const refusal = view.refused.get(difference.id);
  const choice = choiceOf(view, difference);
  return (
    <li className="drift-promise" data-testid="drift-row">
      {/* DRV-FR-ZLVO: the statement opens what each level says. */}
      <button type="button" className="drift-promise__name" id={name} aria-expanded={isOpen} onClick={() => openDriftRow(id, isOpen ? null : difference.id)}>
        {difference.statement}
      </button>
      {difference.recommended && <p>{difference.recommended.reason}</p>}
      <Choice labelledBy={name} value={choice} disabled={view.isBusy} onChange={(next) => chooseDrift(id, difference.id, next)} />
      {refusal && <Refusal difference={difference} refusal={refusal} onShowFile={onShowFile} />}
      {isOpen && <Says sides={difference.sides} />}
    </li>
  );
}

function Choice({ labelledBy, value, disabled, onChange }: { labelledBy: string; value: DriftDecision; disabled: boolean; onChange: (next: DriftDecision) => void }) {
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!step || disabled) return;
    e.preventDefault();
    const at = CHOICES.findIndex((c) => c.answer === value);
    const next = (at + step + CHOICES.length) % CHOICES.length;
    onChange(CHOICES[next].answer);
    e.currentTarget.querySelectorAll<HTMLElement>("button")[next]?.focus();
  };
  return (
    <div className="drift-choice" role="radiogroup" aria-labelledby={labelledBy} onKeyDown={onKeyDown}>
      {CHOICES.map(({ answer, label }) => (
        <button key={answer} type="button" role="radio" aria-checked={value === answer} tabIndex={value === answer ? 0 : -1} disabled={disabled} onClick={() => onChange(answer)}>
          {label}
        </button>
      ))}
    </div>
  );
}

export function MissingWorkActs({ id, view }: { id: string; view: DriftView }) {
  const entries = rowsToAnswer(view).map((difference) => ({ difference, answer: choiceOf(view, difference) }));
  return (
    <>
      <button type="button" className="btn btn--primary" disabled={view.isBusy} onClick={() => void decideDifferences(id, entries, doneWords)}>
        Continue
      </button>
      <span className="drift__note" aria-live="polite">
        {choiceWords(entries)}
      </span>
    </>
  );
}
