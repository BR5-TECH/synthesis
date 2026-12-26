/**
 * One decision in the conversation (`DCC-decision-cards.md` DCC-FR-WLMH,
 * DCC-FR-UOJW, DCC-FR-PBFN, DCC-FR-XMTY): the open card of an item that waits,
 * the line of a decision that was made, or the line of an item that waits for
 * nobody any more.
 */
import type { ReactNode } from "react";

import type { SideThing } from "../../../state/dashboardView";
import type { EditSessionStore } from "../../../state/editSessions";
import type { FactoryPlan } from "../../../state/factoryPlan";
import type { FactoryBrief } from "../../../types/factoryBrief";
import type { FactoryState, HldIndex, InboxItem, ProjectAgent } from "../../../types";
import type { DecisionContext, DecisionEntry } from "../../../types/conversation";
import { FocusProposalCard } from "../../Factory/floor/FocusProposalCard";
import { QueueProposalCard } from "../../Factory/floor/QueueProposalCard";
import { hldFileOf } from "../side/waitsModel";
import { DecidedCard, FoldedCard } from "./CardParts";
import { EditsCard } from "./EditsCard";
import { FailedCard, FollowUpCard, GoCard, LimitCard, MergeCard, QuestionCard, type WorkCardProps } from "./FactoryCards";

/** What every card reads and calls. The page gives it once. */
export interface CardHost {
  discussionId: string;
  /** Null until the inbox is read the first time. */
  inbox: readonly InboxItem[] | null;
  /** The decision entries of the conversation, the oldest first. */
  entries: readonly DecisionEntry[];
  state: FactoryState | null;
  plan: FactoryPlan | null;
  brief: FactoryBrief | null;
  index: HldIndex | null;
  sessions: EditSessionStore;
  agents: readonly ProjectAgent[];
  /** The document that the surface shows, where it shows one. */
  here?: string | null;
  onShow: (thing: SideThing) => void;
  /** DCC-FR-LLJC: open the dialog of the limit. */
  onLimit: () => void;
  onDiscuss: (text: string) => void;
  /** Read again what a decision changed. */
  onChanged: () => void;
}

export function DecisionCard({
  inboxId,
  title,
  commentId,
  host,
  onClose,
}: {
  inboxId: string;
  /** The title that the comment recorded, for an item that is gone. */
  title: string;
  /** The comment that holds the card. Null for the card that the author opened. */
  commentId: string | null;
  host: CardHost;
  onClose?: () => void;
}): ReactNode {
  const item = host.inbox?.find((i) => i.id === inboxId) ?? null;
  const entry = [...host.entries].reverse().find((e) => e.inboxId === inboxId) ?? null;
  const at: DecisionContext = { discussionId: host.discussionId, commentId, inboxId };

  if (!item) {
    if (host.inbox === null) return <FoldedCard word="Reading" tone="quiet" text={title} />;
    if (entry) return <DecidedCard entry={entry} />;
    return <FoldedCard word="Closed" tone="quiet" text={`${title}. It does not wait for you any more.`} testId="card-closed" />;
  }
  const props: WorkCardProps = {
    item,
    at,
    state: host.state,
    plan: host.plan,
    onShow: host.onShow,
    onDecided: host.onChanged,
    onClose,
  };
  const label = (id: string) => host.plan?.byId.get(id)?.name ?? id;
  switch (item.kind) {
    case "run_question":
      return <QuestionCard {...props} />;
    case "failed_run":
      return <FailedCard {...props} />;
    case "cost_gate":
      return <LimitCard {...props} onLimit={host.onLimit} />;
    case "go":
      return item.go ? <GoCard {...props} /> : <FoldedCard word="Waits" tone="quiet" text={item.title} />;
    case "merge":
      return <MergeCard {...props} />;
    case "follow_up":
      return <FollowUpCard {...props} />;
    case "hld_hunk": {
      const path = hldFileOf(item, host.index) ?? item.title;
      return (
        <EditsCard
          here={host.here}
          references={[{ proposalId: item.proposalRef?.id ?? "", artifactId: path, path }]}
          at={at}
          sessions={host.sessions}
          agents={host.agents}
          entries={host.entries}
          onShow={host.onShow}
          onDecided={host.onChanged}
          onClose={onClose}
        />
      );
    }
    case "queue_proposal": {
      const proposal = host.state?.queueProposals.find((p) => p.id === item.proposalRef?.id);
      if (!proposal || !host.state) return <FoldedCard word="Reading" tone="quiet" text={item.title} />;
      return (
        <QueueProposalCard
          proposal={proposal}
          planRevision={host.state.planRevision}
          plan={host.plan}
          label={label}
          surface="floor"
          decidedAt={at}
          onDiscuss={host.onDiscuss}
          onDecided={host.onChanged}
        />
      );
    }
    case "focus_proposal": {
      const proposal = host.brief?.focusProposal ?? null;
      if (!proposal || proposal.id !== item.proposalRef?.id) return <FoldedCard word="Reading" tone="quiet" text={item.title} />;
      return <FocusProposalCard proposal={proposal} label={label} decidedAt={at} onDecided={host.onChanged} />;
    }
  }
}
