/**
 * The page of a follow-up of a run in the side of the Dashboard
 * (`DPR-dashboard-proposal-review.md` DPR-FR-OZTN, DPR-FR-LKQE): its full text,
 * where it comes from, when it starts, and one decision.
 */
import { useEffect, useRef } from "react";

import type { FactoryPlan } from "../../../state/factoryPlan";
import type { FactoryItem, FactoryState } from "../../../types";
import type { DecisionContext } from "../../../types/conversation";
import { itemName } from "../../Factory/tabs/tabModel";
import { TextDiff } from "../../MapPlanProposal/BodyDiff";
import { FollowUpActs, FollowUpSentence, startWords } from "./FollowUpActs";
import { PartText } from "./PartText";
import { STATUS_WORDS } from "./proposalModel";
import { useFollowUp } from "./useFollowUp";

export function FollowUpPage({
  runId,
  followUpId,
  factory,
  plan,
  at,
  onDecided,
  onDiscuss,
  onOpen,
  onOpenRun,
}: {
  runId: string;
  followUpId: string;
  factory: FactoryState | null;
  plan: FactoryPlan | null;
  at: DecisionContext;
  onDecided: () => void;
  onDiscuss: (name: string) => void;
  onOpen: (item: FactoryItem) => void;
  onOpenRun: () => void;
}) {
  const review = useFollowUp({ runId, followUpId, factory, plan, at, onDecided });
  const { entry } = review;
  const { before } = review;
  // The author read the page when it closes.
  const noteRead = useRef(review.noteRead);
  noteRead.current = review.noteRead;
  useEffect(() => () => noteRead.current(), []);
  // DPR-FR-FHLS: the author opened it, so Escape closes it.
  const part = useRef<HTMLElement>(null);
  const shows = entry !== null;
  useEffect(() => {
    if (shows) part.current?.focus({ preventScroll: true });
  }, [shows]);
  if (!entry) {
    return (
      <p className="dash-side__note" role="status">
        {review.error ?? (review.run ? "The run does not hold this follow-up now." : "Reading the follow-up…")}
      </p>
    );
  }
  const open = entry.state === "proposed" || review.unfinished;
  const from = review.origin ? itemName(plan, factory, review.origin.itemId) : (review.run?.input.draftName ?? "the run");
  const state = entry.state === "dismissed" ? "dismissed" : review.item ? STATUS_WORDS[review.item.status] : review.unfinished ? "not in the plan yet" : "task created";
  return (
    <div className="dash-proposal" data-takes-focus data-testid="follow-up-page">
      {review.state.error && (
        <p className="dash-proposal__line" data-tone="bad" role="alert">
          {review.state.error}
        </p>
      )}
      <div className="dash-proposal__body">
        <section className="dash-part" aria-label={entry.title} tabIndex={-1} ref={part}>
          <div className="dash-part__head">
            <b>{entry.kind === "defect" ? "Follow-up, a defect" : "Follow-up"}</b>
            {open && review.origin && <span>starts {startWords(review, factory, plan)}</span>}
            <span className="dash-part__space" />
            {entry.state !== "proposed" && <span className="dash-part__state">{state}</span>}
            {review.item && (
              <button type="button" className="btn btn--ghost btn--sm" onClick={() => onOpen(review.item!)}>
                Open
              </button>
            )}
            {open && (
              <button type="button" className="btn btn--ghost btn--sm" onClick={() => onDiscuss(entry.title)}>
                Discuss
              </button>
            )}
          </div>
          <h4 className="dash-part__name">
            {before && before.title !== entry.title && (
              <>
                <del>{before.title}</del>{" "}
              </>
            )}
            {entry.title}
          </h4>
          <dl className="dash-card__facts">
            <div>
              <dt>From</dt>
              <dd>
                <button type="button" className="dash-link" onClick={onOpenRun}>
                  {from}
                </button>
              </dd>
            </div>
            <div>
              <dt>Why</dt>
              <dd>{entry.reason}</dd>
            </div>
          </dl>
          {before ? (
            <>
              <p className="dash-part__note" role="status">
                The agent changed the text.{" "}
                <button type="button" className="dash-link" onClick={review.noteRead}>
                  Show the text without marks
                </button>
              </p>
              <TextDiff before={before.text} after={entry.description} />
            </>
          ) : (
            <PartText text={entry.description} />
          )}
        </section>
      </div>
      {open && (
        <footer className="dash-proposal__foot">
          <FollowUpSentence review={review} factory={factory} plan={plan} />
          <div className="dash-proposal__acts">
            <FollowUpActs review={review} />
          </div>
        </footer>
      )}
    </div>
  );
}
