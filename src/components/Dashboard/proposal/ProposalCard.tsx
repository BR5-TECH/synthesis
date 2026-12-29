/**
 * The card of a plan proposal in the Dashboard conversation
 * (`DPR-dashboard-proposal-review.md` DPR-FR-QMTA to DPR-FR-OTYM): what the
 * work is, what the author decided before it, its parts, and the acts of the
 * page while the page does not show.
 */
import { useState } from "react";

import { rowTitle } from "../../../state/mapPlan/derive";
import { changedRows, useReadTexts, type PartChange } from "../../../state/mapPlan/readTexts";
import type { FactoryPlan } from "../../../state/factoryPlan";
import type { MapPlanProposal, ProposalUpdateCounts } from "../../../types";
import type { CardHost } from "../cards/DecisionCard";
import { Name, OpenCard, QuietLine } from "../cards/CardParts";
import { ActButtons, ActSentence, RejectForm } from "./Foot";
import { count, headOf, isDecided, partsOf, partState, resultOf, textOf, whenOf, type Part } from "./proposalModel";
import { useProposalReview } from "./useProposalReview";

/** DPR-FR-ZGNI: the words of the discussion that holds the proposal. */
function placeOf({ owner }: MapPlanProposal, plan: FactoryPlan | null): string {
  const target = owner?.target;
  if (target?.kind === "artifact") return `The discussion of ${target.artifactId.split("/").pop()}`;
  const name = target?.kind === "factory" && target.subject ? plan?.byId.get(target.subject)?.name : null;
  return name ? `The discussion of ${name}` : "Another discussion of the project";
}

export function PlanProposalCard({
  discussionId,
  proposalId,
  update,
  newest,
  at,
  from,
  host,
  onClose,
}: {
  discussionId: string;
  proposalId: string;
  update?: ProposalUpdateCounts;
  /** DPR-FR-QMTA: the comment is the newest one that carries the proposal. */
  newest: boolean;
  /** When the comment was posted. */
  at: string;
  /** DCC-FR-OGOR: the source of a request from outside. */
  from?: string | null;
  host: CardHost;
  /** DCC-FR-UOJW: only the card that the author opened can be closed. */
  onClose?: () => void;
}) {
  const [rejecting, setRejecting] = useState(false);
  const review = useProposalReview({ discussionId, proposalId, factory: host.state, plan: host.plan, onDecided: host.onChanged, onSay: (text) => host.onSay(text, discussionId) });
  const { proposal } = review;
  const read = useReadTexts(proposalId);
  const changed = review.held ? changedRows(review.held, read, textOf) : new Map<string, PartChange>();
  // DPR-FR-FHLS: the author opened it, so the focus goes to a part, and Escape closes the page.
  const show = (rowKey: string | undefined = proposal ? partsOf(proposal)[0]?.key : undefined) =>
    host.onShow({ kind: "proposal", discussionId, proposalId, ...(rowKey ? { rowKey } : {}) });
  if (!proposal) {
    if (review.unavailable) {
      return (
        <QuietLine testId="proposal-card-note" action={<Name onOpen={review.readAgain}>Try again</Name>}>
          The proposal could not be read.
        </QuietLine>
      );
    }
    return <QuietLine testId="proposal-card-note">{proposal === undefined ? "Reading the proposal…" : "Closed the proposal. The agent took it back."}</QuietLine>;
  }
  const head = headOf(proposal, review.kindOf);
  const name = <Name onOpen={() => show()}>{head.name}</Name>;
  if (!newest) {
    return (
      <QuietLine at={at} testId="proposal-card-earlier">
        {update ? "Changed" : "Proposed"} {name}
      </QuietLine>
    );
  }
  const shown = host.shownProposal === proposalId;
  if (isDecided(proposal, review.act) && !review.state.stopped) {
    const result = resultOf(proposal, host.state);
    const names = new Set(proposal.rows.map(rowTitle));
    const decidedAt = host.entries.filter((e) => (e.kind === "go" || e.kind === "plan") && names.has(e.subject.name) && e.at >= proposal.createdAt).pop()?.at;
    return (
      <QuietLine at={decidedAt} testId="proposal-card-decided">
        {result.word} {name}
        {result.text && `, ${result.text}`}
      </QuietLine>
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
      onClose={onClose}
      facts={[
        // DPR-FR-ZGNI: the author sees that the talk about it is in another place.
        ["From", from ?? (discussionId === host.discussionId ? null : placeOf(proposal, host.plan))],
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
