/**
 * The discussion column of the roadmap proposal tab (`RMP-roadmap-proposal.md`
 * RMP-FR-WVPE, RMP-FR-OHTM): the Factory discussion of the surface `roadmap`,
 * answered by the agent of the `planning` slot, with its Sees line, and the
 * **Coverage** view of the HLD features that have no plan item.
 *
 * The column is the shared discussion column (`DDS-draft-discussion.md`), so
 * its toggle, its presets, its accelerator, and the proposal cards of its
 * comments are those of each other discussion column.
 */
import { useEffect, useMemo, useState } from "react";

import { identityBlockFor } from "../../hooks/useComments";
import { useDiscussions } from "../../hooks/useDiscussions";
import { logDebug } from "../../logging";
import { requestPendingFocus } from "../../state/discussionFocus";
import { useRailSelection, type ColumnKey } from "../../state/discussionColumn";
import type { FactoryDiscussionTarget, FactorySeesEntry, FactorySelection } from "../../types";
import { DiscussionColumn, discussionsLoadFailures } from "../DraftDiscussion/DiscussionColumn";
import { coverageRows, type FeatureCard } from "./roadmapModel";
import { SeesLine, useFactorySees } from "./SeesLine";
import type { Roadmap } from "./useRoadmap";

type View = "discussion" | "coverage";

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
  fallbackSees,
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
  fallbackSees: FactorySeesEntry[];
  hidden: boolean;
  focusSignal: number;
  onShowCard: (card: FeatureCard) => void;
}) {
  const [view, setView] = useState<View>("discussion");
  const discussions = useDiscussions(target, true);
  const threads = useMemo(() => discussions.discussions.map((d) => d.thread), [discussions.discussions]);
  const [selected, setSelected] = useRailSelection(column);
  useEffect(() => {
    if (selected === null && discussionId !== "") setSelected(discussionId);
    // Only the first discussion of the tab is chosen here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [discussionId]);
  // RMP-FR-HUZJ: Discuss shows the discussion view.
  useEffect(() => {
    if (focusSignal > 0) setView("discussion");
  }, [focusSignal]);
  const sees = useFactorySees(target, selection, fallbackSees);
  const identityBlock = identityBlockFor(discussions.identityError);

  const header = (
    <div className="rmp-column__head">
      {roadmap && (
        <div className="rmp-column__views" role="tablist" aria-label="Column view">
          {(["discussion", "coverage"] as const).map((v) => (
            <button
              key={v}
              type="button"
              role="tab"
              aria-selected={view === v}
              className="rmp-column__view"
              onClick={() => setView(v)}
            >
              {v === "discussion" ? "Discussion" : "Coverage"}
            </button>
          ))}
        </div>
      )}
      <SeesLine entries={sees} testId="rmp-sees" />
    </div>
  );

  return (
    <div className="rmp-column" hidden={hidden} data-testid="rmp-column">
      {header}
      {view === "coverage" && roadmap && <Coverage roadmap={roadmap} onShowCard={onShowCard} />}
      <DiscussionColumn
        hidden={view !== "discussion"}
        column={column}
        target={target}
        noun="roadmap"
        material="roadmap"
        testId="rmp-discussion-column"
        discussions={threads}
        selectedThreadId={selected}
        onSelectThread={setSelected}
        identity={discussions.identity}
        identityBlock={identityBlock ? { message: identityBlock.message, route: identityBlock.route } : null}
        agents={discussions.agents}
        onReply={discussions.reply}
        onSetResolved={discussions.setResolved}
        errors={discussions.errors}
        blocked={false}
        anchor={null}
        onOpenDiscussion={(request) => discussions.open(request.body, request.attachments, null)}
        onOpened={(created) => {
          logDebug(["frontend"], "roadmap discussion opened", {});
          requestPendingFocus(created.id, "composer");
          setSelected(created.id);
        }}
        ownerLabel="Roadmap"
        focusSignal={focusSignal}
        opening={{ placeholder: "Ask about the roadmap…" }}
        loadFailures={discussionsLoadFailures(discussions)}
      />
    </div>
  );
}
