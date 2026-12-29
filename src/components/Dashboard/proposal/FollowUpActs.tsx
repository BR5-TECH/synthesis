/**
 * The acts on a follow-up (`DPR-dashboard-proposal-review.md` DPR-FR-LKQE), for
 * its card and its page.
 */
import { useState } from "react";

import type { FactoryPlan } from "../../../state/factoryPlan";
import type { FactoryState } from "../../../types";
import { RejectReason } from "../../RejectReason";
import { itemName } from "../../Factory/tabs/tabModel";
import type { FollowUpReview } from "./useFollowUp";

/** After which task the follow-up starts, in words. */
export function startWords(review: FollowUpReview, factory: FactoryState | null, plan: FactoryPlan | null): string {
  return review.after ? `after ${itemName(plan, factory, review.after.itemId)} merges` : "at once";
}

/** DPR-FR-LKQE: what **Go** does. */
export function FollowUpSentence({ review, factory, plan }: { review: FollowUpReview; factory: FactoryState | null; plan: FactoryPlan | null }) {
  if (!review.known) return <p>Reading where the task goes…</p>;
  if (review.origin === null) return <p>This run belongs to no feature, so the follow-up becomes a task outside the plan.</p>;
  return (
    <p>
      <b>Go</b> {review.item ? "approves the task" : "adds the task to the plan, approves it,"} and starts it {startWords(review, factory, plan)}.
      {factory?.paused ? " New runs are paused, so nothing starts until you resume." : ""}
    </p>
  );
}

export function FollowUpActs({ review }: { review: FollowUpReview }) {
  const [dismissing, setDismissing] = useState(false);
  const { state, entry } = review;
  if (!entry || (entry.state !== "proposed" && !review.unfinished)) return null;
  const busy = state.busy !== null;
  const inFeature = review.origin !== null;
  // DCC-FR-FMRI.
  if (dismissing && entry.state === "proposed") {
    return (
      <RejectReason
        effect="This dismisses the follow-up. No task is made."
        act="Dismiss"
        working="Dismissing…"
        busy={busy}
        onReject={(reason) => review.decide("dismiss", reason)}
        onCancel={() => setDismissing(false)}
      />
    );
  }
  return (
    <>
      <button type="button" className="btn btn--primary btn--sm" disabled={busy || !review.known} onClick={() => review.decide(inFeature ? "go" : "accept")} data-testid="follow-up-primary">
        {busy ? "Working…" : inFeature || !review.known ? "Go" : "Create task"}
      </button>
      {inFeature && !review.item && (
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => review.decide("plan")}>
          Add to the plan only
        </button>
      )}
      {entry.state === "proposed" && (
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => setDismissing(true)}>
          Dismiss…
        </button>
      )}
    </>
  );
}
