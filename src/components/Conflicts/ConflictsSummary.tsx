/**
 * The conflicts in the details of the synthesis status control
 * (`SSC-synthesis-status-chrome.md` SSC-FR-NMZV): who changed the same things, the
 * first ones, and the way to the panel.
 */
import { showConflicts } from "../../state/conflictRoutes";
import { isOpen, useConflicts } from "../../state/conflicts";
import { itemOf, othersOf, placeOf, questionOf, shortName } from "./model";

const SHOWN = 4;

export function ConflictsSummary({ onDone }: { onDone: () => void }) {
  const { list } = useConflicts();
  const open = (list?.conflicts ?? []).filter(isOpen);
  const others = othersOf(open).map(shortName);
  const who = others.length === 1 ? `You and ${others[0]}` : "You and others";
  const what = open.length === 1 ? "the same thing" : `the same ${open.length} things`;
  // The control gets the focus first, so that the side can give it back (DSD-FR-FXZT).
  const go = (id: string | null) => {
    onDone();
    showConflicts(id);
  };
  return (
    <div data-testid="synthesis-status-conflicts">
      <p className="synthesis-status__lead">{list ? `${who} changed ${what}` : "Two people changed the same things"}</p>
      <p className="t-ui-sm synthesis-status__line">
        Everybody uses the shared version. Yours waits until you decide. All other changes are shared.
      </p>
      <div className="synthesis-status__conflicts">
        {open.slice(0, SHOWN).map((conflict) => (
          <button key={conflict.id} type="button" className="cfl-row" onClick={() => go(conflict.id)}>
            <span className="cfl-row__main">
              <strong>{questionOf(conflict, list?.plan)}</strong>
              <small>{placeOf(conflict, itemOf(conflict, list?.plan ?? [])).text}</small>
            </span>
          </button>
        ))}
        {open.length > SHOWN && <p className="synthesis-status__more">{open.length - SHOWN} more</p>}
      </div>
      <div className="synthesis-status__actions">
        <button type="button" className="btn btn--ghost btn--sm" onClick={onDone}>
          Later
        </button>
        <button type="button" className="btn btn--primary btn--sm" onClick={() => go(null)}>
          Decide now
        </button>
      </div>
    </div>
  );
}
