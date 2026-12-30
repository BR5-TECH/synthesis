/**
 * One decision in the conversation (`DCC-decision-cards.md` DCC-FR-WLMH,
 * DCC-FR-UOJW, DCC-FR-PBFN, DCC-FR-XMTY, DCC-FR-KEUL): the open card of an item
 * that waits, the line of a decision that was made, or the line of an item that
 * waits for nobody any more.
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
import { ClosedLine, DecidedCard, QuietLine } from "./CardParts";
import { ConflictsCard } from "./ConflictsCard";
import { DriftCard } from "./DriftCard";
import { RequestCard } from "./RequestCard";
import { EditsCard } from "./EditsCard";
import { PlanProposalCard } from "../proposal/ProposalCard";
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
  /** The document that stands beside the conversation, or in the tab of the card. */
  shown?: string | null;
  onShow: (thing: SideThing) => void;
  /** DPR-FR-BPCL: the proposal or the follow-up that the side shows, by its id. */
  shownProposal?: string | null;
  /** DCC-FR-VZRU: the drift check that the side shows. */
  shownDrift?: string | null;
  /** DPR-FR-RVEH, DPR-FR-ZGNI: post a message of the author in the discussion that holds the proposal. */
  onSay: (text: string, discussionId: string) => unknown;
  /** DCC-FR-LLJC: open the dialog of the limit. */
  onLimit: (at: DecisionContext) => void;
  onDiscuss: (text: string) => void;
  /** Read again what a decision changed. */
  onChanged: () => void;
}

/** The decisions that take an inbox item of each kind away. */
const DECIDES: Partial<Record<string, readonly DecisionEntry["kind"][]>> = {
  run_question: ["answer", "discard"],
  failed_run: ["restart", "send_back", "discard"],
  cost_gate: ["limit", "resume"],
  go: ["go", "approve", "plan"],
  merge: ["merge", "send_back"],
  queue_proposal: ["queue"],
  focus_proposal: ["focus"],
};

/**
 * DCC-FR-XMTY: the decision of another surface on the item of a card. Such an
 * entry names no inbox item. The id of an inbox item is its kind with its source
 * (DIB-FR-SHUT), which is a run, a plan item, a proposal, or nothing. The rows of a
 * proposal have no id in the plan before the decision, so the title names them.
 */
export function decidedElsewhere(
  inboxId: string,
  since: string | null,
  title: string,
  { entries, state }: Pick<CardHost, "entries" | "state">,
): DecisionEntry | null {
  const [kind, ...rest] = inboxId.split(":");
  const source = rest.join(":");
  const item = state?.items.find((i) => i.runs.includes(source))?.itemId;
  const ofProposal = /^(plan|package):/.test(source);
  const isAbout = ({ kind: subject, ref, name }: DecisionEntry["subject"]) =>
    ofProposal ? name === title : subject === "project" || source === "" || ref === source || (item !== undefined && ref === item);
  const from = since === null ? null : Date.parse(since);
  return (
    [...entries]
      .reverse()
      .find(
        (e) =>
          !e.inboxId &&
          e.outcome !== "undone" &&
          from !== null &&
          Date.parse(e.at) >= from &&
          DECIDES[kind]?.includes(e.kind) === true &&
          isAbout(e.subject),
      ) ?? null
  );
}

export function DecisionCard({
  inboxId,
  title,
  commentId,
  since = null,
  host,
  onClose,
  onOpenEntry,
}: {
  inboxId: string;
  /** The title that the comment recorded, for an item that is gone. */
  title: string;
  /** The comment that holds the card. Null for the card that the author opened. */
  commentId: string | null;
  /** When the card was shown: a decision before that is not about it. */
  since?: string | null;
  host: CardHost;
  onClose?: () => void;
  /** DCC-FR-PBFN: open the subject of a decision. */
  onOpenEntry?: (entry: DecisionEntry) => void;
}): ReactNode {
  const item = host.inbox?.find((i) => i.id === inboxId) ?? null;
  const entry = [...host.entries].reverse().find((e) => e.inboxId === inboxId) ?? decidedElsewhere(inboxId, since, title, host);
  const at: DecisionContext = { discussionId: host.discussionId, commentId, inboxId };

  if (!item) {
    if (host.inbox === null) return <QuietLine>Reading {title}…</QuietLine>;
    if (entry) return <DecidedCard entry={entry} onOpen={onOpenEntry} />;
    // DCC-FR-WDHZ: no entry says who answered, and the thread of the request does.
    const reason = inboxId.startsWith("request_question:") ? "The questions are answered or closed." : "It does not wait for you any more.";
    return <ClosedLine name={title} reason={reason} />;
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
    case "go": {
      // DCC-FR-QUUO: a package, and the rows of a proposal in no package, have the card of the proposal.
      const scope = item.go?.scope;
      const proposal =
        scope?.kind === "package"
          ? { discussionId: scope.discussionId, proposalId: scope.proposalId }
          : !item.go && item.proposalRef?.discussionId
            ? { discussionId: item.proposalRef.discussionId, proposalId: item.proposalRef.id }
            : null;
      if (proposal) return <PlanProposalCard {...proposal} newest at={item.since} from={item.from} host={host} onClose={onClose} />;
      return item.go ? <GoCard {...props} /> : <QuietLine>{item.title} waits in the discussion that proposed it.</QuietLine>;
    }
    case "request_question":
      return <RequestCard {...props} />;
    case "conflict":
      return <ConflictsCard {...props} />;
    case "drift":
      return item.proposalRef ? <DriftCard checkId={item.proposalRef.id} request={item.title} host={host} onClose={onClose} /> : null;
    case "merge":
      return <MergeCard {...props} />;
    case "follow_up":
      return <FollowUpCard {...props} shown={host.shownProposal === `${item.runId} ${item.proposalRef?.id}`} />;
    case "hld_hunk": {
      const path = hldFileOf(item, host.index) ?? item.title;
      return (
        <EditsCard
          here={host.here}
          shown={host.shown}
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
      if (!host.state) return <QuietLine>Reading {item.title}…</QuietLine>;
      if (!proposal) return <ClosedLine name={item.title} reason="The proposal is no longer there." />;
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
      if (!host.brief) return <QuietLine>Reading {item.title}…</QuietLine>;
      if (!proposal || proposal.id !== item.proposalRef?.id) return <ClosedLine name={item.title} reason="The proposal is no longer there." />;
      return <FocusProposalCard proposal={proposal} label={label} decidedAt={at} onDecided={host.onChanged} />;
    }
  }
}
