/**
 * The card of a plan proposal in the Dashboard conversation
 * (`DPR-dashboard-proposal-review.md` DPR-FR-QMTA to DPR-FR-OTYM): what the
 * work is, what the author decided before it, its parts, and the acts of the
 * page while the page does not show.
 */
import { useState } from "react";

import { rowTitle } from "../../../state/mapPlan/derive";
import { changedRows, useReadTexts, type PartChange } from "../../../state/mapPlan/readTexts";
import type { ProposalUpdateCounts } from "../../../types";
import type { CardHost } from "../cards/DecisionCard";
import { FoldedCard, OpenCard } from "../cards/CardParts";
import { ActButtons, ActSentence, RejectForm } from "./Foot";
import { count, headOf, isDecided, partsOf, partState, resultOf, textOf, whenOf, type Part } from "./proposalModel";
import { useProposalReview } from "./useProposalReview";

export function PlanProposalCard({
  discussionId,
  proposalId,
  update,
  newest,
  at,
  host,
}: {
  discussionId: string;
  proposalId: string;
  update?: ProposalUpdateCounts;
  /** DPR-FR-QMTA: the comment is the newest one that carries the proposal. */
  newest: boolean;
  /** When the comment was posted. */
  at: string;
  host: CardHost;
}) {
  const [rejecting, setRejecting] = useState(false);
  const review = useProposalReview({ discussionId, proposalId, factory: host.state, plan: host.plan, onDecided: host.onChanged, onSay: host.onSay });
  const { proposal } = review;
  const read = useReadTexts(proposalId);
  const changed = review.held ? changedRows(review.held, read, textOf) : new Map<string, PartChange>();
  // DPR-FR-FHLS: the author opened it, so the focus goes to a part, and Escape closes the page.
  const show = (rowKey: string | undefined = proposal ? partsOf(proposal)[0]?.key : undefined) =>
    host.onShow({ kind: "proposal", discussionId, proposalId, ...(rowKey ? { rowKey } : {}) });
  if (!proposal) {
    return (
      <FoldedCard
        word="Proposal"
        tone="quiet"
        text={review.unavailable ? "could not be read" : proposal === undefined ? "Reading…" : "The agent took it back"}
        testId="proposal-card-note"
      />
    );
  }
  const head = headOf(proposal, review.kindOf);
  if (!newest) {
    return (
      <FoldedCard
        word={update ? "Changed" : "Proposed"}
        tone="quiet"
        text={head.name}
        at={at}
        action={
          <button type="button" className="dash-link" onClick={() => show()}>
            Open
          </button>
        }
        testId="proposal-card-earlier"
      />
    );
  }
  const shown = host.shownProposal === proposalId;
  if (isDecided(proposal, review.act) && !review.state.stopped) {
    const result = resultOf(proposal, host.state);
    return (
      <div className="dash-done" data-current={shown || undefined} data-testid="proposal-card-decided">
        <div className="dash-done__line">
          <button type="button" className="dash-done__open" onClick={() => show()}>
            <span className="dash-done__word" data-tone={result.tone}>
              {result.word}
            </span>
            <span className="dash-done__text">
              <b>{head.name}</b> {result.text}
            </span>
          </button>
        </div>
      </div>
    );
  }
  const parts = partsOf(proposal);
  const items = parts.filter((p) => p.level === "item");
  // DPR-FR-UVNO: the tasks of the one feature, else the parts at the top.
  const rows = items.length === 1 && parts.every((p) => p === items[0] || p.level === "task") ? parts.filter((p) => p.level === "task") : parts.filter((p) => p.level !== "task" && !(head.what && p === parts[0]));
  const note = (part: Part): string => {
    const state = partState(part, proposal, host.state);
    if (state) return state.words;
    const tasks = parts.filter((p) => p.head === part.key).length;
    return whenOf(part, parts) || (tasks > 0 ? count(tasks, "task") : "");
  };
  return (
    <OpenCard
      testId="proposal-card"
      title={
        <button type="button" className="dash-proposal-card__title" onClick={() => show()}>
          {head.what ? `${head.what}: ${head.name}` : head.name}
        </button>
      }
      aside={
        shown ? undefined : (
          <button type="button" className="dash-link" onClick={() => show()}>
            Read it all
          </button>
        )
      }
      facts={[
        ["You decided", proposal.decided],
        ["Touches", proposal.touches],
      ]}
      lead={head.line}
      error={review.state.error}
      actions={
        shown ? (
          <span className="dash-card__note dash-proposal-card__at">Read it and decide at the right.</span>
        ) : rejecting ? (
          <RejectForm
            busy={review.state.busy !== null}
            onCancel={() => setRejecting(false)}
            onReject={(reason) => {
              void review.reject(reason).then((ok) => ok && setRejecting(false));
            }}
          />
        ) : (
          <div className="dash-proposal-card__acts">
            <ActSentence review={review} factory={host.state} />
            <div className="dash-proposal__acts">
              <ActButtons review={review} onReject={() => setRejecting(true)} />
            </div>
          </div>
        )
      }
    >
      {rows.length > 0 && (
        <ol className="dash-edits">
          {rows.map((part, i) => (
            <li key={part.key}>
              <button type="button" data-state={part.row.state === "waiting" ? undefined : part.row.state} onClick={() => show(part.key)}>
                <b>{part.number ?? i + 1}</b>
                <span>{rowTitle(part.row)}</span>
                {changed.has(part.key) ? <span className="badge badge--ok">{changed.get(part.key)?.added ? "new" : "changed"}</span> : <em>{note(part)}</em>}
              </button>
            </li>
          ))}
        </ol>
      )}
    </OpenCard>
  );
}
