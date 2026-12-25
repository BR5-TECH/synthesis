/**
 * One executor of the pool (RXU-FR-PLST, RXU-FR-LAST, RXU-FR-XJOD).
 */
import { useEffect, useState, type Ref } from "react";

import type { ExecutorView } from "../../types/compute";
import { ComputeFix } from "./ComputeFix";
import { EXECUTOR_KINDS, EXECUTOR_STATES, usageText } from "./computeText";

/** The pips stay readable up to this capacity. The text says it in each case. */
const MOST_PIPS = 8;

export type Direction = "up" | "down";

interface ExecutorRowProps {
  executor: ExecutorView;
  /** The place in the order, from zero. */
  at: number;
  count: number;
  onMove: (direction: Direction) => void;
  onRemove: () => void;
  /** EXP-FR-CAPA: for this machine alone. */
  onLimit: (runs: number | null) => void;
  /** RXU-FR-XJOD: the author ended the cause of the failure. */
  onFixed: () => void;
  moveRef: (direction: Direction) => Ref<HTMLButtonElement>;
}

function LimitField({ value, onChange }: { value: number | null; onChange: (runs: number | null) => void }) {
  const [text, setText] = useState(value?.toString() ?? "");
  useEffect(() => setText(value?.toString() ?? ""), [value]);
  const commit = () => {
    const runs = Math.floor(Number(text));
    const next = text.trim() === "" || !(runs > 0) ? null : runs;
    setText(next?.toString() ?? "");
    if (next !== value) onChange(next);
  };
  return (
    <label className="executor__limit">
      Runs at one time
      <input
        className="input"
        type="number"
        min={1}
        max={99}
        placeholder="No limit"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            commit();
          }
        }}
      />
    </label>
  );
}

export function ExecutorRow({
  executor,
  at,
  count,
  onMove,
  onRemove,
  onLimit,
  onFixed,
  moveRef,
}: ExecutorRowProps) {
  const { providerId, label, kind, maxRuns, inUse, state, message, code } = executor;
  const last = count === 1;
  const move = (direction: Direction, edge: boolean) => (
    <button
      type="button"
      ref={moveRef(direction)}
      className="btn btn--ghost btn--sm"
      // Not `disabled`, so the button keeps the focus at the end of the list.
      aria-disabled={edge}
      aria-label={`Move ${label} ${direction}`}
      onClick={() => !edge && onMove(direction)}
    >
      {direction === "up" ? "Up" : "Down"}
    </button>
  );
  return (
    <li className="executor" data-state={state} aria-label={label}>
      <span className="executor__place" aria-hidden="true">
        {at + 1}
      </span>
      <div className="executor__what">
        <span className="executor__name">{label}</span>
        <span className="executor__kind">{EXECUTOR_KINDS[kind]}</span>
      </div>
      <div className="executor__use">
        {maxRuns !== null && maxRuns <= MOST_PIPS && (
          <span className="executor__pips" aria-hidden="true">
            {Array.from({ length: maxRuns }, (_, n) => (
              <i key={n} data-used={n < inUse} />
            ))}
          </span>
        )}
        <span>{usageText(inUse, maxRuns)}</span>
      </div>
      <span className="executor__state">{EXECUTOR_STATES[state]}</span>
      <div className="executor__acts">
        {move("up", at === 0)}
        {move("down", at === count - 1)}
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          aria-label={`Remove ${label}`}
          aria-disabled={last}
          aria-describedby={last ? "executor-last" : undefined}
          onClick={() => !last && onRemove()}
        >
          Remove
        </button>
      </div>
      {message && <p className="executor__message">{message}</p>}
      {message && providerId && (
        <div className="executor__fix">
          <ComputeFix providerId={providerId} label={label} code={code} onFixed={onFixed} />
        </div>
      )}
      {last && (
        <p className="executor__message" id="executor-last">
          A project needs one executor, so this one cannot be removed.
        </p>
      )}
      {kind === "this_machine" && <LimitField value={maxRuns} onChange={onLimit} />}
    </li>
  );
}
