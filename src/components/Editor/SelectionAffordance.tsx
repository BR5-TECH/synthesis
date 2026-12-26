/**
 * CMT-FR-05, DSD-FR-NELW: what a selection of text offers beside it: the
 * comment glyph, or **Ask** with the name of the agent in the Dashboard side.
 *
 * One element for both surfaces (CMT-FR-02), placed by whichever of them made
 * the selection: its point is already in that surface's own coordinates, so
 * the button sits with the passage rather than at a fixed corner of the tab.
 */
import { Icon } from "../icons";
import type { PendingSelection } from "./selection";

export function SelectionAffordance({
  selection,
  ask,
  onActivate,
}: {
  selection: PendingSelection;
  /** The nickname of the agent, where the selection asks it. */
  ask?: string;
  onActivate: () => void;
}) {
  const label = ask === undefined ? "Comment on selection" : `Ask ${ask}`;
  return (
    <button
      type="button"
      className={
        ask === undefined
          ? "editor__comment-affordance"
          : "editor__comment-affordance editor__comment-affordance--ask btn btn--primary btn--sm"
      }
      aria-label={label}
      title={label}
      style={{ top: selection.top, left: selection.left }}
      // The press must not take the selection away before the click.
      onMouseDown={(e) => e.preventDefault()}
      onClick={onActivate}
    >
      {ask === undefined ? <Icon.Comment size={14} /> : label}
    </button>
  );
}
