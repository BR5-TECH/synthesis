/**
 * The decision on a proposal (`DPR-dashboard-proposal-review.md` DPR-FR-ESGD to
 * DPR-FR-DQSY): one sentence that says what the primary act does, and the acts.
 * The foot of the page and the card draw the same buttons.
 */
import { useEffect, useRef, useState, type ReactNode } from "react";

import type { FactoryState } from "../../../types";
import { actSentence } from "./proposalModel";
import type { ProposalReview } from "./useProposalReview";

const WORKING: Readonly<Record<string, string>> = {
  go: "Working…",
  plan: "Adding…",
  accept: "Accepting…",
  approve: "Accepting…",
  reject: "Rejecting…",
  retry: "Trying again…",
};

/** The name of the primary act. */
export function primaryName(review: ProposalReview): string {
  if (review.state.stopped || review.act === "retry") return "Try again";
  switch (review.act) {
    case "accept":
      return "Accept";
    case "accept_and_approve":
      return "Accept and approve";
    default:
      return review.overlaps ? "Go…" : "Go";
  }
}

/** DPR-FR-ESGD: what the primary act does. */
export function ActSentence({ review, factory }: { review: ProposalReview; factory: FactoryState | null }) {
  if (!review.proposal || review.act === "none" || review.act === "retry") return null;
  if (review.overlaps) return <p>Two tasks change the same files, so choose in the window which one goes first.</p>;
  if (!review.ready) return <p>{review.readError ?? "Reading what the Go does…"}</p>;
  const name = review.act === "accept_and_approve" ? "Accept" : primaryName({ ...review, state: { ...review.state, stopped: null } });
  return (
    <p>
      <b>{name}</b>
      {actSentence(review.act, review.proposal, review.previews, factory, review.kindOf)}
    </p>
  );
}

export function ActButtons({ review, onReject, children }: { review: ProposalReview; onReject: () => void; children?: ReactNode }) {
  const { act, state } = review;
  const busy = state.busy !== null;
  if (act === "none" && !state.stopped) return <>{children}</>;
  const primary = () => {
    if (state.stopped || act === "retry") review.tryAgain();
    else if (act === "accept" || act === "accept_and_approve") review.accept(act === "accept_and_approve");
    else review.go();
  };
  const goes = act === "go" || act === "unpublished";
  return (
    <>
      <button
        type="button"
        className="btn btn--primary btn--sm"
        disabled={busy || (act === "go" && !review.ready && !state.stopped)}
        onClick={primary}
        data-testid="proposal-primary"
      >
        {state.busy ? (WORKING[state.busy] ?? primaryName(review)) : primaryName(review)}
      </button>
      {goes && !state.stopped && (
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={review.plan}>
          Add to the plan only
        </button>
      )}
      {act === "accept_and_approve" && !state.stopped && (
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => review.accept(false)}>
          Accept only
        </button>
      )}
      {act !== "unpublished" && act !== "retry" && !state.stopped && (
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={onReject}>
          Reject…
        </button>
      )}
      {children}
    </>
  );
}

/** DPR-FR-RVEH: what is wrong, in one field that can stay empty. */
export function RejectForm({ busy, onReject, onCancel }: { busy: boolean; onReject: (reason: string) => void; onCancel: () => void }) {
  const [reason, setReason] = useState("");
  const field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => field.current?.focus(), []);
  return (
    <div
      className="dash-proposal__reject"
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.preventDefault();
        e.stopPropagation();
        onCancel();
      }}
    >
      <textarea
        ref={field}
        className="input"
        rows={2}
        aria-label="What is wrong"
        placeholder="What is wrong? You can leave this empty."
        value={reason}
        onChange={(e) => setReason(e.target.value)}
      />
      <p>The agent reads this, and can send a new proposal.</p>
      <div className="dash-proposal__acts">
        <button type="button" className="btn btn--default btn--sm" disabled={busy} onClick={() => onReject(reason)}>
          {busy ? "Rejecting…" : "Reject"}
        </button>
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={onCancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}
