/**
 * The full feature view of one feature card of a roadmap proposal
 * (`RMP-roadmap-proposal.md` RMP-FR-DXVQ through RMP-FR-DNBG, RMP-FR-RBLK):
 * the view of `FeatureView.tsx` with the decisions of the row, the edit of its
 * stories, the body diff of an update of the agent, and `J` and `K` among the
 * cards.
 */
import { useEffect, useMemo, useState } from "react";

import { logDebug } from "../../logging";
import type { FactoryDiscussionTarget } from "../../types";
import { openPackageGo } from "../../state/mapPlan/packages";
import { useMapPlan } from "../MapPlanProposal";
import { FeatureView, type FeatureSubject, type FeatureTabLayout } from "./FeatureView";
import { PackageChanges } from "./PackageChanges";
import { RoadmapDiscussion } from "./RoadmapDiscussion";
import type { FeatureCard } from "./roadmapModel";
import type { Roadmap } from "./useRoadmap";
import { factoryColumn } from "../../state/discussionColumn";

/** RMP-FR-NAZM: the body of each row as the view first showed it, for the session. */
const firstBodies = new Map<string, string>();

/** Forget the first bodies. Tests only. */
export function resetFirstBodiesForTest(): void {
  firstBodies.clear();
}

/** RMP-FR-EHXP: the muted line of the header. */
export function metaOf(card: FeatureCard, agent: string | null): string {
  const parts = [
    agent ? `@${agent}` : null,
    card.milestone.kind === "none" ? null : card.milestone.title,
    card.doc.after ? `after ${card.doc.after}` : null,
    card.cites.length > 0 ? `cites ${card.cites.join(", ")}` : null,
  ];
  return parts.filter((p) => p !== null).join(" · ");
}

export function RowFeatureView({
  roadmap,
  card,
  cards,
  target,
  agent,
  overlay,
  onShow,
  onClose,
  onOpenAsTab,
  layout,
}: {
  roadmap: Roadmap;
  /** Null where the row was withdrawn. */
  card: FeatureCard | null;
  cards: readonly FeatureCard[];
  target: FactoryDiscussionTarget;
  agent: string | null;
  overlay: boolean;
  onShow: (card: FeatureCard) => void;
  onClose?: () => void;
  onOpenAsTab?: () => void;
  /** RMP-FR-OZFI / RMP-FR-DTUN: the resizable columns of a feature tab. */
  layout?: FeatureTabLayout;
}) {
  const { store } = useMapPlan();
  const [scenario, setScenario] = useState<{ story: string | null; index: number } | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [focus, setFocus] = useState(0);
  useEffect(() => {
    setScenario(null);
    setEditing(null);
  }, [card?.id]);

  // RMP-FR-NAZM: the agent's body, against the one the view first showed.
  const agentRow = card ? store.proposalOf(card.discussionId, card.proposalId)?.rows.find((r) => r.key === card.row.key) : undefined;
  const agentBody = agentRow?.kind === "create_issue" ? (agentRow.fields.body ?? "") : null;
  if (card && agentBody !== null && !firstBodies.has(card.id)) firstBodies.set(card.id, agentBody);
  const first = card ? firstBodies.get(card.id) : undefined;
  const update =
    card && card.state === "to decide" && agentBody !== null && first !== undefined && first !== agentBody
      ? { before: first, after: agentBody }
      : null;

  const at = card ? cards.findIndex((c) => c.id === card.id) : -1;
  const subject = useMemo<FeatureSubject | null>(
    () =>
      card
        ? {
            state: card.state,
            label: card.label,
            name: card.name,
            meta: metaOf(card, agent),
            doc: card.doc,
            place: "this proposal",
            update,
          }
        : null,
    [card, agent, update],
  );

  const toDecide = card?.state === "to decide";
  const busy = card ? roadmap.busy(card) : false;
  const storyId = scenario?.story ?? undefined;
  const actions = card && (
    <>
      {toDecide && card.row.kind === "create_issue" && (
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          disabled={busy}
          onClick={() => setEditing(card.row.kind === "create_issue" ? (card.row.fields.body ?? "") : "")}
        >
          Edit stories
        </button>
      )}
      <button type="button" className="btn btn--ghost btn--sm" onClick={() => setFocus((n) => n + 1)}>
        Discuss
      </button>
      {toDecide && (
        <>
          <button type="button" className="btn btn--sm" disabled={busy} onClick={() => void roadmap.reject(card)}>
            Reject
          </button>
          <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={() => void roadmap.accept(card)}>
            Accept feature
          </button>
          {card.changes.length > 0 && (
            <button
              type="button"
              className="btn btn--sm"
              disabled={busy}
              onClick={() => openPackageGo(store, card.discussionId, card.proposalId, card.row.key)}
            >
              Go…
            </button>
          )}
        </>
      )}
    </>
  );

  // RMP-FR-EEOU: the edit stays a row edit until the accept.
  const editor =
    editing !== null && card ? (
      <div className="rmp-fv__edit">
        <textarea
          className="rmp-fv__edit-area"
          aria-label={`Stories of ${card.label}`}
          value={editing}
          onChange={(e) => setEditing(e.target.value)}
        />
        <div className="rmp-fv__edit-actions">
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => setEditing(null)}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn--primary btn--sm"
            onClick={() => {
              store.setEdit(card.discussionId, card.proposalId, card.row.key, "body", { body: editing });
              logDebug(["frontend"], "roadmap feature stories edited", {});
              setEditing(null);
            }}
          >
            Keep the edit
          </button>
        </div>
      </div>
    ) : undefined;

  return (
    <FeatureView
      subject={subject}
      position={card && at >= 0 ? `${at + 1} of ${cards.length}` : null}
      overlay={overlay}
      selectedScenario={scenario?.index ?? null}
      onSelectScenario={setScenario}
      onNext={at >= 0 && at < cards.length - 1 ? () => onShow(cards[at + 1]) : undefined}
      onPrevious={at > 0 ? () => onShow(cards[at - 1]) : undefined}
      onClose={onClose}
      onOpenAsTab={onOpenAsTab}
      actions={actions}
      barLine={
        toDecide
          ? "Accept adds the feature and its stories to the plan. No tasks start until you approve its change requests."
          : null
      }
      editing={editor}
      layout={layout}
      packaged={card && card.changes.length > 0 ? <PackageChanges changes={card.changes} /> : undefined}
      discussion={
        <RoadmapDiscussion
          target={target}
          column={factoryColumn(`feature-view:${roadmap.discussionId}`)}
          discussionId={roadmap.discussionId}
          selection={{
            ...(card?.itemId ? { itemId: card.itemId } : {}),
            ...(card?.cites[0] ? { featureId: card.cites[0] } : {}),
            ...(storyId ? { story: storyId } : {}),
            ...(scenario ? { scenario: String(scenario.index + 1) } : {}),
          }}
          fallbackSees={[
            ...(card ? [{ kind: "feature", label: `${card.label} all stories`, ref: card.id }] : []),
            ...(scenario ? [{ kind: "feature", label: `${storyId ?? card?.label ?? ""} · scenario ${scenario.index + 1}`, ref: null }] : []),
            ...(card && card.cites.length > 0 ? [{ kind: "hld", label: `HLD ${card.cites.join(", ")}`, ref: null }] : []),
            { kind: "plan", label: "plan", ref: null },
            { kind: "isolation", label: "no source code", ref: null },
          ]}
          hidden={layout?.split.view.hidden ?? false}
          focusSignal={focus}
          onShowCard={onShow}
        />
      }
    />
  );
}
