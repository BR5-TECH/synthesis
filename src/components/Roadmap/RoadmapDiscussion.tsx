/**
 * The discussion column of the roadmap proposal tab and of the feature view
 * (`RMP-roadmap-proposal.md` RMP-FR-WVPE, RMP-FR-OHTM): the docked Factory
 * discussion of `FFL-factory-floor.md` on the surface of its target, answered
 * by the agent of the `planning` slot, with the **Coverage** view of the HLD
 * features that have no plan item as its second view (FFL-FR-ECZA).
 */
import { useEffect } from "react";

import { useRailSelection, type ColumnKey } from "../../state/discussionColumn";
import type { FactoryDiscussionTarget, FactorySelection } from "../../types";
import { FactoryFloorColumn } from "../Factory/floor/FactoryFloorColumn";
import { coverageRows, type FeatureCard } from "./roadmapModel";
import type { Roadmap } from "./useRoadmap";

function Coverage({ roadmap, onShowCard }: { roadmap: Roadmap; onShowCard: (card: FeatureCard) => void }) {
  const rows = coverageRows(roadmap.index, roadmap.gaps.data, roadmap.cards);
  if (roadmap.gaps.error && !roadmap.gaps.data) return <p className="rmp-coverage__note">{roadmap.gaps.error}</p>;
  if (rows.length === 0) return <p className="rmp-coverage__note">Each HLD feature has a plan item.</p>;
  return (
    <ul className="rmp-coverage" aria-label="HLD features with no plan item" data-testid="rmp-coverage">
      {rows.map((row) => (
        <li key={row.featureId} className="rmp-coverage__row" data-uncovered={row.cards.length === 0 ? "true" : undefined}>
          <div className="rmp-coverage__feature">
            <span className="rmp-coverage__id">{row.featureId}</span>
            <span className="rmp-coverage__title">{row.title}</span>
            {row.cards.length === 0 && <span className="badge badge--warn">no card cites it</span>}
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
