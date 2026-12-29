/** The parts that the steps of the drift review share (`DRV-drift-review.md`). */
import { useState, type ReactNode } from "react";

import { editsOf } from "../../state/driftRules";
import type { DriftRefusal } from "../../state/driftChecks";
import { openHldFile, openProjectFile } from "../../state/factoryTabs";
import type { DriftDifference, DriftSide, HldEdit } from "../../types";
import { TextDiff } from "../MapPlanProposal/BodyDiff";
import { LEVEL_NAMES, placeWords, refusalWords } from "./words";

export function Link({ children, onClick, disabled }: { children: ReactNode; onClick: () => void; disabled?: boolean }) {
  return (
    <button type="button" className="drift-link" disabled={disabled} onClick={onClick}>
      {children}
    </button>
  );
}

function openPlace(side: DriftSide): void {
  if (!side.path) return;
  if (side.level === "hld" && side.ref) openHldFile(side.path, { featureId: side.ref });
  else openProjectFile(side.path);
}

/** DRV-FR-ZLVO: what the HLD, the specification, and the code say. */
export function Says({ sides }: { sides: readonly DriftSide[] }) {
  return (
    <dl className="drift-says" data-testid="drift-says">
      {sides.map((side, i) => (
        <div key={i}>
          <dt>{LEVEL_NAMES[side.level]}</dt>
          <dd>
            {side.quote === null || side.path === null ? (
              <span className="drift-says__none">Says nothing about it.</span>
            ) : (
              <>
                <span className="drift-says__quote" data-level={side.level}>
                  {side.quote}
                </span>
                <Link onClick={() => openPlace(side)}>{placeWords(side)}</Link>
              </>
            )}
          </dd>
        </div>
      ))}
    </dl>
  );
}

export function ShowSays({ sides, beside }: { sides: readonly DriftSide[]; beside?: ReactNode }) {
  const [isOpen, setIsOpen] = useState(false);
  return (
    <>
      <div className="drift-links">
        {beside}
        <button type="button" className="drift-link" aria-expanded={isOpen} onClick={() => setIsOpen((open) => !open)}>
          {isOpen ? "Hide what each one says" : "Show what each one says"}
        </button>
      </div>
      {isOpen && <Says sides={sides} />}
    </>
  );
}

/** How many edits show before the author asks for the others. */
const FIRST_EDITS = 2;

/** DRV-FR-ZACW: the edits, with the removed and the added words marked. */
export function Edits({ edits }: { edits: readonly HldEdit[] }) {
  const [isWhole, setIsWhole] = useState(false);
  const shown = isWhole || edits.length <= FIRST_EDITS + 1 ? edits : edits.slice(0, FIRST_EDITS);
  return (
    <div className="drift-edits">
      {shown.map((edit, i) => (
        <div key={i}>
          {edit.old === "" && edit.heading && <p className="drift-edits__place">New under {edit.heading}</p>}
          <TextDiff before={edit.old} after={edit.new} />
        </div>
      ))}
      {shown.length < edits.length && <Link onClick={() => setIsWhole(true)}>Show the other {edits.length - shown.length}</Link>}
    </div>
  );
}

/** DRV-FR-KMMA. */
export function Refusal({ difference, refusal, onShowFile }: { difference: DriftDifference; refusal: DriftRefusal; onShowFile: (path: string) => void }) {
  const { text, act } = refusalWords(refusal);
  const path = editsOf(difference, refusal.answer)[0]?.path;
  return (
    <p className="drift-refusal" role="alert">
      {text} {act && path && <Link onClick={() => onShowFile(path)}>{act}</Link>}
    </p>
  );
}
