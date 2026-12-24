/**
 * What the review found for each behavior that the task asks for
 * (`MGD-merge-decision.md` MGD-FR-LZFV, MGD-FR-LMLD). It is information: it
 * holds no action and disables none.
 */
import { useId, useState } from "react";

import type { BehaviorCheck } from "../../../types";
import { behaviorWords } from "./mgdModel";

export function BehaviorList({ behaviors }: { behaviors: readonly BehaviorCheck[] }) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  if (behaviors.length === 0) return null;
  const rows = [
    ...behaviors.filter((b) => b.state === "not_clear"),
    ...behaviors.filter((b) => b.state === "confirmed"),
  ];
  return (
    <div className="fac-mgd__behaviors" data-testid="mgd-behaviors">
      <button
        type="button"
        className="fac-mgd__behaviors-line"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        onClick={() => setOpen((on) => !on)}
      >
        <span className="fac-mgd__chevron" aria-hidden="true" data-open={open || undefined} />
        {behaviorWords(behaviors)}
      </button>
      {open && (
        <ul role="list" className="fac-mgd__behavior-rows" id={listId} aria-label="What the review found" tabIndex={0}>
          {rows.map((row, index) => (
            <li key={index} className="fac-mgd__behavior">
              <span>{row.behavior}</span>
              <span className="fac-mgd__behavior-state">
                {row.state === "not_clear" ? "not clear" : "confirmed"}
                {row.note && `: ${row.note}`}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
