/**
 * The discussion column of the roadmap proposal tab and of the feature view
 * (`RMP-roadmap-proposal.md` RMP-FR-WVPE, RMP-FR-OHTM): the docked Factory
 * discussion of `FFL-factory-floor.md` on the surface of its target, answered
 * by the agent of the `planning` slot, with the **Coverage** view of the HLD
 * features that have no plan item as its second view (FFL-FR-ECZA).
 */
import { useEffect } from "react";

import { useRailSelection, type ColumnKey } from "../../state/discussionColumn";
import { hldIndexLoaded } from "../../state/hldIndex";
import type { FactoryDiscussionTarget, FactorySelection } from "../../types";
import { FactoryFloorColumn } from "../Factory/floor/FactoryFloorColumn";
import { coverageRows, hasHldFile, type FeatureCard } from "./roadmapModel";
import type { Roadmap } from "./useRoadmap";

/** RMP-FR-WVPE: what the coverage says with no gap and no check. */
const NO_CHECK_NOTE = "No check ran yet. Text with no requirement ID needs a check to show its gaps.";

function Coverage({ roadmap, onShowCard }: { roadmap: Roadmap; onShowCard: (card: FeatureCard) => void }) {
  const rows = coverageRows(roadmap.index, roadmap.gaps.data, roadmap.cards);
  const note = (text: string) => <p className="rmp-coverage__note">{text}</p>;
  if (roadmap.gaps.error && !roadmap.gaps.data) return note(roadmap.gaps.error);
  // Nothing is said about the coverage before the gaps and the index are read.
  if (!roadmap.gaps.data || (!hasHldFile(roadmap.index) && !hldIndexLoaded())) return null;
  if (!hasHldFile(roadmap.index)) return note("The project has no HLD file.");
  if (rows.length === 0) return note(roadmap.gaps.data.checkedAt === null ? NO_CHECK_NOTE : "The HLD has no gap.");
  return (
    <ul className="rmp-coverage" aria-label="Gaps in the HLD" data-testid="rmp-coverage">
      {rows.map((row) => (
        <li key={row.featureId} className="rmp-coverage__row" data-uncovered={row.cards.length === 0 ? "true" : undefined}>
          <div className="rmp-coverage__feature">
            <span className="rmp-coverage__id">{row.featureId}</span>
            {row.title !== row.featureId && <span className="rmp-coverage__title">{row.title}</span>}
            {row.cards.length === 0 && <span className="badge badge--warn">no card links it</span>}
          </div>
          {row.cards.length > 0 && (
            <div className="rmp-coverage__cards">
              {row.cards.map((card) => (
                <button key={card.id} type="button" className="btn btn--ghost btn--sm" onClick={() => onShowCard(card)}>
                  {card.label} {card.name}
                </button>
              ))}
            </div>
          )}
        </li>
      ))}
    </ul>
  );
}

export function RoadmapDiscussion({
  target,
  column,
  discussionId,
  roadmap,
  selection,
  about,
  hidden,
  focusSignal,
  onShowCard,
}: {
  target: FactoryDiscussionTarget;
  column: ColumnKey;
  /** The discussion that the tab shows first. */
  discussionId: string;
  /** RMP-FR-WVPE: the roadmap of the Coverage view. Absent, the column has no Coverage view. */
  roadmap?: Roadmap;
  selection: FactorySelection;
  /** FFL-FR-FKUE: the name of what is selected, or null. */
  about: string | null;
  hidden: boolean;
  focusSignal: number;
  onShowCard: (card: FeatureCard) => void;
}) {
  const [selected, setSelected] = useRailSelection(column);
  useEffect(() => {
    if (selected === null && discussionId !== "") setSelected(discussionId);
    // Only the first discussion of the tab is chosen here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [discussionId]);
  return (
    <FactoryFloorColumn
      target={target}
      column={column}
      selection={selection}
      about={about}
      hidden={hidden}
      focusSignal={focusSignal}
      noun="roadmap"
      ownerLabel="Roadmap"
      // FFL-FR-AUNT.
      subject={target.surface === "feature" ? "this feature" : "the roadmap"}
      testId="rmp"
      initialThreadId={discussionId !== "" ? discussionId : undefined}
      secondView={roadmap ? { label: "Coverage", content: <Coverage roadmap={roadmap} onShowCard={onShowCard} /> } : undefined}
    />
  );
}
