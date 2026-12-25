/**
 * One feature card of the roadmap proposal tab (`RMP-roadmap-proposal.md`
 * RMP-FR-BTBA through RMP-FR-HUZJ): the decision state, the ID and name, the
 * cited HLD features, the summary, the muted facts line, and the actions of
 * its state. A selected card takes the keys `Space`, `A`, `R`, and `D`.
 */
import { useEffect, useState, useSyncExternalStore, type KeyboardEvent } from "react";

import { openPackageGo } from "../../state/mapPlan/packages";
import { useMapPlan } from "../MapPlanProposal";
import { PackageChanges } from "./PackageChanges";
import { approvalOf, STATE_TONE, type FeatureCard as Card } from "./roadmapModel";
import type { Roadmap } from "./useRoadmap";

/** RMP-FR-BTBA: the muted line of the card. */
function factsOf(card: Card): string[] {
  const { doc } = card;
  const stories = doc.stories.length;
  const facts: string[] = [];
  if (doc.value) facts.push(`value: ${doc.value}`);
  // RMP-FR-KILY: a body that does not follow the form has no story or scenario count.
  if (doc.form) {
    facts.push(`${stories} ${stories === 1 ? "story" : "stories"} · ${doc.scenarios} ${doc.scenarios === 1 ? "scenario" : "scenarios"}`);
  }
  if (doc.after) facts.push(`after ${doc.after}`);
  return facts;
}

/** RMP-FR-HUZJ: the milestones that **Move to…** offers. */
function MoveMenu({ card, onDone }: { card: Card; onDone: () => void }) {
  const { store } = useMapPlan();
  useSyncExternalStore(store.subscribe, store.getVersion);
  // MPV-FR-PCKR: the milestones of the plan come from the plan catalog.
  useEffect(() => store.loadCatalog(), [store]);
  const catalog = store.snapshot().catalog;
  const options = (catalog?.milestones ?? []).filter((m) => m.state === "open");
  return (
    <div className="rmp-move" role="menu" aria-label="Move to milestone">
      {catalog === undefined && <p className="rmp-move__note">Reading the milestones…</p>}
      {catalog === null && <p className="rmp-move__note">The milestones could not be read.</p>}
      {options.map((m) => (
        <button
          key={String(m.number)}
          type="button"
          role="menuitem"
          className="rmp-move__item"
          onClick={() => {
            store.setEdit(card.discussionId, card.proposalId, card.row.key, "milestone", {
              milestone: { number: m.number, title: m.title },
            });
            onDone();
          }}
        >
          {m.title}
        </button>
      ))}
    </div>
  );
}

export function FeatureCard({
  card,
  roadmap,
  selected,
  onSelect,
  onOpen,
  onDiscuss,
}: {
  card: Card;
  roadmap: Roadmap;
  selected: boolean;
  onSelect: () => void;
  onOpen: () => void;
  onDiscuss: () => void;
}) {
  const [moving, setMoving] = useState(false);
  const { store } = useMapPlan();
  const busy = roadmap.busy(card);
  const refusal = roadmap.refusal(card);
  const approval = approvalOf(roadmap.state.data, card.itemId);
  const refusedApproval = card.itemId !== null && roadmap.notApproved.has(card.itemId);
  const notApproved = card.state === "accepted" && (approval === "not_approved" || refusedApproval);
  const toDecide = card.state === "to decide";
  const approving = card.itemId !== null && roadmap.approving.has(card.itemId);

  // RMP-FR-CAEW: the keys of a selected card. A key in a control of the card is the control's.
  const onKey = (e: KeyboardEvent<HTMLElement>) => {
    if (e.target !== e.currentTarget || e.metaKey || e.ctrlKey || e.altKey) return;
    const key = e.key.toLowerCase();
    if (e.key === " ") onOpen();
    else if (key === "a" && toDecide && !busy) void roadmap.accept(card);
    else if (key === "r" && toDecide && !busy) void roadmap.reject(card);
    else if (key === "d") onDiscuss();
    else return;
    e.preventDefault();
  };

  return (
    <article
      className="rmp-card"
      data-selected={selected ? "true" : undefined}
      data-state={card.state}
      tabIndex={0}
      aria-label={`${card.label} ${card.name}, ${card.state}`}
      data-testid={`rmp-card-${card.row.key}`}
      data-card-id={card.id}
      onFocus={onSelect}
      onClick={onSelect}
      onKeyDown={onKey}
    >
      <header className="rmp-card__head">
        <span className={`badge badge--${STATE_TONE[card.state]}`}>{card.state}</span>
        <span className="rmp-card__id">{card.label}</span>
        <span className="rmp-card__name">{card.name}</span>
        {card.cites.length > 0 && <span className="rmp-card__cites">cites {card.cites.join(", ")}</span>}
      </header>
      {card.doc.summaryLine && <p className="rmp-card__summary">{card.doc.summaryLine}</p>}
      {(factsOf(card).length > 0 || card.doc.openDecision) && (
        <p className="rmp-card__facts">
          {factsOf(card).join(" · ")}
          {card.doc.openDecision && (
            <span className="rmp-card__decision"> · open HLD decision: {card.doc.openDecision}</span>
          )}
        </p>
      )}
      <PackageChanges changes={card.changes} />
      {notApproved && (
        <p className="rmp-card__note" role="status">
          Added to the plan, not approved.
        </p>
      )}
      {card.state === "failed" && card.row.error && <p className="rmp-card__error">{card.row.error.message}</p>}
      {refusal && <p className="rmp-card__error">{refusal}</p>}
      <div className="rmp-card__actions">
        {toDecide && (
          <>
            <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={() => void roadmap.accept(card)}>
              Accept feature
            </button>
            {/* RMP-FR-DTPP: the whole package, in one step. */}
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
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => void roadmap.reject(card)}>
              Reject
            </button>
            <button type="button" className="btn btn--ghost btn--sm" onClick={onDiscuss}>
              Discuss
            </button>
            <span className="rmp-card__move">
              <button
                type="button"
                className="btn btn--ghost btn--sm"
                aria-expanded={moving}
                aria-haspopup="menu"
                disabled={busy || card.row.kind !== "create_issue"}
                onClick={() => setMoving((m) => !m)}
              >
                Move to…
              </button>
              {moving && <MoveMenu card={card} onDone={() => setMoving(false)} />}
            </span>
          </>
        )}
        {notApproved && card.itemId && (
          <button type="button" className="btn btn--primary btn--sm" disabled={approving} onClick={() => void roadmap.approve(card.itemId!)}>
            Approve
          </button>
        )}
        {card.state === "accepted" && approval === "approved" && card.itemId && (
          <button type="button" className="btn btn--ghost btn--sm" disabled={approving} onClick={() => void roadmap.revoke(card.itemId!)}>
            Revoke approval
          </button>
        )}
        {card.state === "rejected" && (
          <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => void roadmap.reopen(card)}>
            Reopen
          </button>
        )}
        <button type="button" className="btn btn--sm" onClick={onOpen}>
          Open full feature
        </button>
        {toDecide && selected && (
          <span className="rmp-card__keys" aria-hidden="true">
            <kbd>Space</kbd> open <kbd>A</kbd> <kbd>R</kbd> <kbd>D</kbd>
          </span>
        )}
      </div>
    </article>
  );
}
