/**
 * Where the accepted edits of a proposal go, in one line, with **Change…**
 * (`PCR-prompt-change-review.md` PCR-FR-KDGK). The card and the review bar show the
 * same line.
 */
import { changeDestination, destinationWords, useEditDestinations, type PlacedEdits } from "../../state/editDestinations";

export function DestinationLine({ edits, disabled = false }: { edits: PlacedEdits; disabled?: boolean }) {
  const places = useEditDestinations(edits.proposalId);
  if (places === null) return null;
  const active = places.options.find((o) => o.destination.kind === "active");
  // A project with no repository has one place only.
  if (places.options.length === 1 && active?.branch === null) return null;
  const words = places.selected && destinationWords(places.selected);
  return (
    <p className="edit-goes" data-testid="edit-destination">
      <span>
        {words ? (
          <>
            {words.lead} <b>{words.name}</b>
            {words.tail}
          </>
        ) : (
          "Choose where it goes"
        )}
      </span>
      <button type="button" className="dash-link" disabled={disabled} onClick={(event) => {
        // WebKit gives a clicked button no focus, so the dialog could not give it back.
        event.currentTarget.focus();
        void changeDestination(edits);
      }}>
        Change…
      </button>
    </p>
  );
}
