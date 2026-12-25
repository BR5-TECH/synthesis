/**
 * The overlaps between the rows of a Go or of a start (`BTD-batch-decision.md`
 * BTD-FR-DASO, BTD-FR-TGXF), each with the choice to hold the later one.
 */
import { overlapKey, type HoldChoice } from "./tabs/btdModel";
import type { Overlap } from "./tabs/tabModel";

export function GoOverlaps({
  overlaps,
  choices,
  nameOf,
  onPick,
}: {
  overlaps: readonly Overlap[];
  choices: ReadonlyMap<string, HoldChoice>;
  nameOf: (id: string) => string;
  onPick: (key: string, choice: HoldChoice) => void;
}) {
  if (overlaps.length === 0) return null;
  return (
    <div className="fac-btd__overlaps" role="group" aria-label="Overlaps">
      <p className="fac-btd__overlap-head">
        {overlaps.length} {overlaps.length === 1 ? "overlap" : "overlaps"}.
      </p>
      {overlaps.map((o) => {
        const key = overlapKey(o);
        const choice = choices.get(key) ?? "hold";
        return (
          <div key={key} className="fac-btd__overlap" data-testid={`btd-overlap-${key}`}>
            <p className="fac-btd__overlap-line">
              {nameOf(o.a)} and {nameOf(o.b)} have no edge, but both change {o.paths.join(", ")}.
            </p>
            <label className="fac-btd__choice">
              <input type="radio" name={key} checked={choice === "hold"} onChange={() => onPick(key, "hold")} />
              Hold {nameOf(o.b)} until {nameOf(o.a)} merges
            </label>
            <label className="fac-btd__choice">
              <input type="radio" name={key} checked={choice === "run"} onChange={() => onPick(key, "run")} />
              Run both, resolve in the pull requests
            </label>
          </div>
        );
      })}
    </div>
  );
}
