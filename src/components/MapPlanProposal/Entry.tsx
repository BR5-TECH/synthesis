/**
 * MPV-FR-IBSF .. MPV-FR-FNIS, MPV-FR-QZUD: the summary row of a plan proposal
 * in a Map discussion. It is the only part of the proposal the discussion
 * shows; the review opens as a sheet over the Delivery canvas. The row of a
 * comment that updated the proposal names the counts of that update.
 */
import { createContext, useCallback, useContext, useEffect, useSyncExternalStore, type ReactNode } from "react";

import { formatRelative } from "../ProjectPicker";
import {
  changesOnlyItem,
  decidedCount,
  proposalStatus,
  rowStatuses,
  summaryOf,
  updateSummaryOf,
} from "../../state/mapPlan/derive";
import type { ProposalUpdateCounts } from "../../types";
import { useMapPlan } from "./host";
import { openFactoryTab } from "../../state/factoryTabs";
import { StatusWord } from "./parts";
import { OpenItemContext, ProposalCard } from "./ProposalCard";

export interface PlanEntryProps {
  discussionId: string;
  proposalId: string;
  /** MPV-FR-QZUD: the counts of the update that the comment made, if it made one. */
  update?: ProposalUpdateCounts;
  /** MPV-FR-AAFF: the handle of the agent whose comment carries the proposal. */
  proposer?: string;
}

/** DPR-FR-QMTA: how the Dashboard conversation draws a proposal. Null in each other discussion. */
export const PlanCardContext = createContext<((entry: PlanEntryProps) => ReactNode) | null>(null);

export function MapPlanEntry(props: PlanEntryProps) {
  const card = useContext(PlanCardContext);
  return card ? card(props) : <EntryRow {...props} />;
}

/** The newest update of each proposal in the shown discussion, by proposal (MPV-FR-DXRP). */
export const NewestProposalContext = createContext<ReadonlyMap<string, ProposalUpdateCounts | undefined> | null>(null);

export function EntryRow({
  discussionId,
  proposalId,
  proposer,
  update,
}: PlanEntryProps) {
  const { store, host } = useMapPlan();
  useSyncExternalStore(store.subscribe, store.getVersion);
  const snap = store.snapshot();
  const openItem = useContext(OpenItemContext);
  const newest = useContext(NewestProposalContext);

  useEffect(() => store.want(discussionId), [store, discussionId]);
  useEffect(() => {
    if (proposer) store.noteProposer(proposalId, proposer);
  }, [store, proposalId, proposer]);
  const buttonRef = useCallback(
    (el: HTMLButtonElement | null) => (el ? store.registerReturn(proposalId, el) : undefined),
    [store, proposalId],
  );

  const list = snap.proposals.get(discussionId);
  if (list === null || list === undefined) {
    return (
      <p className="pp-entry pp-entry--note" role="status">
        {snap.unavailable.has(discussionId) ? "The plan proposal could not be read." : "Reading the plan proposal…"}
      </p>
    );
  }
  const proposal = list.find((p) => p.id === proposalId);
  if (!proposal) return null;
  // MPV-FR-KHDK: the newest comment that carries the proposal shows the card.
  if (openItem && openItem.newest.get(proposalId) === update && changesOnlyItem(proposal, openItem.itemId)) {
    return <ProposalCard proposal={proposal} proposer={proposer ?? snap.proposers.get(proposalId)} item={openItem} />;
  }

  // MPV-FR-DXRP: with no review on the surface, the card is the way to read and decide.
  if (!host && newest?.has(proposalId) && newest.get(proposalId) === update) {
    return <ProposalCard proposal={proposal} proposer={proposer ?? snap.proposers.get(proposalId)} item={null} />;
  }

  const status = proposalStatus(rowStatuses(proposal, snap.busy));
  const decided = decidedCount(proposal);
  const total = proposal.rows.length;
  // MPV-FR-GYLV: the decided count after the first decision, the time once no row waits.
  const note =
    status === "pending" || status === "applying"
      ? decided > 0
        ? `${decided} of ${total}`
        : null
      : formatRelative(proposal.createdAt);
  const shown = snap.review?.proposalId === proposalId;
  const label = shown ? "Hide review" : status === "pending" || status === "applying" ? "Review" : "Show review";
  const summary = update ? updateSummaryOf(update) : summaryOf(proposal);

  const ownerTarget = proposal.owner?.target;
  const roadmapOwner =
    ownerTarget?.kind === "factory" && ownerTarget.surface === "roadmap" ? ownerTarget : null;

  const toggle = () => {
    if (shown) {
      store.closeReview();
      return;
    }
    host?.showDelivery();
    store.openReview(discussionId, proposalId);
  };

  return (
    // The button is the control; a click anywhere on the row does the same for a pointer.
    <div
      className="pp-entry"
      data-testid="map-plan-entry"
      data-status={status}
      onClick={(e) => {
        if (host && e.target === e.currentTarget) toggle();
      }}
    >
      <span className="pp-chg" aria-hidden="true">
        CHG
      </span>
      <span className="pp-entry__name">Plan proposal</span>
      <span className="pp-entry__sum" title={summary}>
        {summary}
      </span>
      <StatusWord status={status} note={note} />
      {/* RMP-FR-HRGM: a proposal of the roadmap discussion opens in the roadmap proposal tab. */}
      {roadmapOwner && (
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={() => openFactoryTab({ kind: "roadmap", discussionId, subject: roadmapOwner.subject })}
          data-testid="map-plan-entry-roadmap"
        >
          Open roadmap
        </button>
      )}
      {host && (
        <button
          ref={buttonRef}
          type="button"
          className="btn btn--default btn--sm"
          aria-expanded={shown}
          aria-label={`${label}: plan proposal, ${summary}, ${status}`}
          onClick={toggle}
          data-testid="map-plan-entry-toggle"
        >
          {label}
        </button>
      )}
    </div>
  );
}
