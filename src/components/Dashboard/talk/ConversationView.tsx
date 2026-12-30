/**
 * The messages, the cards, and the composer of the Dashboard conversation
 * (`DSH-dashboard.md` DSH-FR-GRDL, DSH-FR-SFTB, `DCC-decision-cards.md`
 * DCC-FR-WLMH). The Dashboard, the **Project** view of a document tab, and the
 * small window of the agent draw the conversation with this component. It draws
 * with the shared `DiscussionSurface`, so a message reads as in each other
 * discussion.
 */
import { useCallback, useMemo, type ReactNode } from "react";

import { logInfo } from "../../../logging";
import { setMessageSubject, readMessageSubject, useMessageSubject, withQuote } from "../../../state/messageSubject";
import { useQuestionSet } from "../../../state/questionSets";
import type { NewMessages } from "../../../state/newMessages";
import { useDefaultAgentName } from "../../../state/defaultAgentName";
import type { AgentDream, AttachmentInput, Comment, CommentQuote } from "../../../types";
import type { DecisionEntry, Topic } from "../../../types/conversation";
import { identityBlockFor } from "../../../hooks/useComments";
import { DiscussionSurface } from "../../discussion";
import { ComposerPlaceholderContext } from "../../discussion/composerPlaceholder";
import { SubjectChip } from "../../discussion/SubjectChip";
import { ChangeCardProvider, CommentExtrasProvider, StreamNamesProvider, type StreamNames } from "../../TaskDiscussion/stream/commentExtras";
import { useFactoryCards } from "../../Factory/floor/useFactoryCards";
import { PlanCardContext, type PlanEntryProps } from "../../MapPlanProposal";
import { AgentMark } from "../AgentMark";
import { PlanProposalCard } from "../proposal/ProposalCard";
import { clockOf, DecidedCard, Name, QuietLine } from "../cards/CardParts";
import { DecisionCard, type CardHost } from "../cards/DecisionCard";
import { DriftCard } from "../cards/DriftCard";
import { EditsCard, type EditReference } from "../cards/EditsCard";
import type { Conversation } from "./useConversation";
import { DecisionRow } from "./DecisionRow";
import { scrollToMessage } from "./scrollToMessage";
import { DreamRow, useDreams } from "./DreamRow";
import { topicOfSet } from "./RestParts";
import { createdDocuments, dayWords, looseEntries, placeEntries } from "./talkModel";

/** The decisions on the proposals that a comment holds as a card of `FFL-factory-floor.md`. */
const PROPOSAL_KINDS: ReadonlySet<DecisionEntry["kind"]> = new Set(["queue", "focus", "resume"]);

const NAMES: Pick<StreamNames, "own" | "timeOf" | "agentMark"> = {
  own: "You",
  timeOf: clockOf,
  agentMark: (
    <span className="dash-who-mark">
      <AgentMark size={12} />
    </span>
  ),
};

/** What stands between two messages at its time. */
type Row = { at: string } & ({ entry: DecisionEntry } | { dream: AgentDream });

/** DSH-FR-NLRW: where the messages start that the author did not see before. */
function NewLine({ count }: { count: number }) {
  return (
    <div className="dash-new" role="separator" aria-label={count === 1 ? "1 new message" : `${count} new messages`} data-testid="new-messages">
      <span aria-hidden="true" />
      {count === 1 ? "1 new message" : `${count} new messages`}
      <span aria-hidden="true" />
    </div>
  );
}

/** The id of the inbox item of the edits of a proposal, so a card of either kind is one. */
const editsKey = (proposalId: string) => `hld_hunk:${proposalId}`;

export interface ConversationViewProps {
  conversation: Conversation;
  host: CardHost;
  /** The owner name for the focus registry: one surface of a discussion is active at a time. */
  owner: string;
  /** The nickname of the agent, for the composer. */
  placeholder: string;
  /** DSH-FR-HELS: the index of the first comment that shows. */
  visibleFrom?: number;
  /** What stands above the first shown comment, such as the line of the cut. */
  head?: ReactNode;
  /** What stands after the last message, above the composer. */
  tail?: ReactNode;
  /** What stands below the composer. */
  below?: ReactNode;
  /** DCC-FR-UOJW: the card that the author opened. */
  current?: { inboxId: string; title: string; at?: number } | null;
  onCloseCurrent?: () => void;
  /** The open topics, for the question set of the agent. */
  topics: readonly Topic[];
  onDropTopic: (topic: Topic) => void;
  /** The clock of the page. */
  now?: Date;
  onOpenEntry: (entry: DecisionEntry) => void;
  /** Called after a message of the author was taken. */
  onPosted?: () => void;
  /** DSH-FR-NLRW: the messages that the author did not see before. */
  fresh?: NewMessages | null;
  /** DSH-FR-IMDF: the page shows the dreams of the agent. */
  withDreams?: boolean;
}

export function ConversationView({
  conversation,
  host,
  owner,
  placeholder,
  visibleFrom = 0,
  head,
  tail,
  below,
  current = null,
  onCloseCurrent,
  topics,
  onDropTopic,
  now,
  onOpenEntry,
  onPosted,
  fresh = null,
  withDreams = false,
}: ConversationViewProps) {
  const agent = useDefaultAgentName();
  const { dreams, read: readDreams } = useDreams(withDreams);
  const { thread, discussions, entries } = conversation;
  const subject = useMessageSubject();
  const comments = useMemo(() => thread?.comments ?? [], [thread]);
  const shown = useMemo(() => comments.slice(visibleFrom), [comments, visibleFrom]);
  const firstShownId = shown[0]?.id ?? null;
  const cutTime = visibleFrom > 0 ? Date.parse(comments[visibleFrom - 1].createdAt) : null;

  const threadId = thread?.id ?? null;
  const placed = useMemo(() => {
    const rows: Row[] = [
      ...looseEntries(entries, comments, threadId).map((entry) => ({ at: entry.at, entry })),
      ...dreams.map((dream) => ({ at: dream.endedAt, dream })),
    ];
    const visible = rows.filter((row) => cutTime === null || Date.parse(row.at) > cutTime);
    // A dream before the first loaded message has no place yet.
    const first = (thread?.earlierComments ?? 0) > 0 && comments[0] ? Date.parse(comments[0].createdAt) : null;
    const placeable = visible.filter((row) => "entry" in row || first === null || Date.parse(row.at) >= first);
    placeable.sort((a, b) => Date.parse(a.at) - Date.parse(b.at));
    return placeEntries(placeable, shown);
  }, [entries, dreams, comments, shown, cutTime, threadId, thread?.earlierComments]);
  /** DSH-FR-SFTB, DSH-FR-YDRX: what stands at one place: its decisions as one row, and then its dreams. */
  const rowsNode = (rows: readonly Row[], under: string | null) => {
    const decided = rows.flatMap((row) => ("entry" in row ? [row.entry] : []));
    const dreamt = rows.flatMap((row) => ("dream" in row ? [row.dream] : []));
    if (rows.length === 0) return null;
    return (
      <div className="dash-quiets">
        {decided.length > 0 && <DecisionRow key={decided[0].id} entries={decided} now={now ?? new Date()} under={under} onOpen={onOpenEntry} />}
        {dreamt.map((dream) => (
          <DreamRow key={dream.id} dream={dream} agent={agent} onUndone={readDreams} />
        ))}
      </div>
    );
  };

  const factoryCards = useFactoryCards({
    thread: thread?.id ?? null,
    surface: "floor",
    factory: host.state,
    plan: host.plan,
    onDiscuss: host.onDiscuss,
    onChanged: host.onChanged,
    proposedLine: false,
  });
  // DCC-FR-WYWI: the newest comment that names an item holds its card. The edits of a
  // proposal are one item, also where a later comment names them by their inbox item.
  const { cardAt, editsOf } = useMemo(() => {
    const at = new Map<string, string>();
    const edits = new Map<string, EditReference>();
    for (const comment of comments)
      for (const a of comment.attachments) {
        if (a.kind === "promptProposal") {
          at.set(editsKey(a.proposalId), comment.id);
          edits.set(editsKey(a.proposalId), { proposalId: a.proposalId, artifactId: a.artifactId, path: a.path });
        }
        else if (a.kind === "decisionCards") for (const item of a.items) at.set(item.inboxId, comment.id);
      }
    return { cardAt: at, editsOf: edits };
  }, [comments]);
  const editsCard = useCallback(
    (comment: Comment, references: readonly EditReference[]) => (
      <EditsCard
        key={references[0].proposalId}
        here={host.here}
        shown={host.shown}
        references={references}
        at={{ discussionId: host.discussionId, commentId: comment.id }}
        sessions={host.sessions}
        agents={host.agents}
        entries={host.entries}
        onShow={host.onShow}
        onDecided={host.onChanged}
      />
    ),
    [host],
  );
  const earlier = useCallback(
    (key: string, words: string, name: string) => (
      <QuietLine key={key} testId="card-earlier">
        {words} <Name onOpen={() => scrollToMessage(document.body, threadId ?? "", cardAt.get(key) ?? "")}>{name}</Name>
      </QuietLine>
    ),
    [cardAt, threadId],
  );
  const extras = useCallback(
    (comment: Comment): ReactNode => {
      const cards = comment.attachments.flatMap((a) => (a.kind === "decisionCards" ? a.items : []));
      // DCC-FR-PBFN: a proposal of this comment goes when it is decided, so its line stands in its place.
      const decided = entries.filter((e) => e.commentId === comment.id && !e.inboxId && PROPOSAL_KINDS.has(e.kind) && e.outcome !== "undone");
      const work = factoryCards(comment);
      const made = createdDocuments(comment);
      const others = (work || decided.length > 0 || made.length > 0) && (
        <>
          {made.map((path) => (
            <QuietLine key={path} testId="created-document">
              New document <Name onOpen={() => host.onShow({ kind: "document", path })}>{path}</Name>
            </QuietLine>
          ))}
          {work}
          {decided.map((entry) => (
            <DecidedCard key={entry.id} entry={entry} onOpen={onOpenEntry} />
          ))}
        </>
      );
      const checks = comment.attachments.flatMap((a) => (a.kind === "driftCheck" ? [a] : []));
      if (cards.length + checks.length === 0) return others || null;
      return (
        <div className="dash-cards">
          {cards.map((card) => {
            if (cardAt.get(card.inboxId) !== comment.id) return earlier(card.inboxId, "Showed", card.title);
            const edits = editsOf.get(card.inboxId);
            if (edits) return editsCard(comment, [edits]);
            return (
              <DecisionCard key={card.inboxId} inboxId={card.inboxId} title={card.title} commentId={comment.id} since={comment.createdAt} host={host} onOpenEntry={onOpenEntry} />
            );
          })}
          {checks.map((check) => (
            <DriftCard key={check.checkId} checkId={check.checkId} request={check.request} host={host} />
          ))}
          {others}
        </div>
      );
    },
    [factoryCards, entries, host, onOpenEntry, cardAt, editsOf, editsCard, earlier],
  );
  // DCC-FR-XVCS: the edits of one comment make one card, at the first of its rows.
  const changeCard = useCallback(
    (comment: Comment, proposalId: string): ReactNode => {
      const references: EditReference[] = comment.attachments.flatMap((a) =>
        a.kind === "promptProposal" ? [{ proposalId: a.proposalId, artifactId: a.artifactId, path: a.path }] : [],
      );
      if (references[0]?.proposalId !== proposalId) return <></>;
      const isHere = (r: EditReference) => cardAt.get(editsKey(r.proposalId)) === comment.id;
      const here = references.filter(isHere);
      const lines = references.filter((r) => !isHere(r)).map((r) => earlier(editsKey(r.proposalId), "Proposed edits in", r.path.split("/").pop() ?? r.path));
      if (here.length === 0) return <>{lines}</>;
      const card = editsCard(comment, here);
      return lines.length === 0 ? card : <>{lines}{card}</>;
    },
    [editsCard, cardAt, earlier],
  );

  // DPR-FR-QMTA: the newest comment of a proposal holds its card.
  const newestOf = useMemo(() => {
    const newest = new Map<string, Comment>();
    for (const comment of comments) for (const a of comment.attachments) if (a.kind === "mapPlanProposal") newest.set(a.proposalId, comment);
    return newest;
  }, [comments]);
  const planCard = useCallback(
    ({ discussionId, proposalId, update }: PlanEntryProps): ReactNode => {
      const holds = (c: Comment | undefined) => c?.attachments.some((a) => a.kind === "mapPlanProposal" && a.proposalId === proposalId && a.update === update);
      const newest = newestOf.get(proposalId);
      const own = holds(newest) ? newest : comments.find(holds);
      return <PlanProposalCard discussionId={discussionId} proposalId={proposalId} update={update} newest={own === newest} at={own?.createdAt ?? ""} host={host} />;
    },
    [newestOf, comments, host],
  );

  const reply = async (id: string, body: string, quotes: CommentQuote[], attachments: AttachmentInput[]) => {
    const held = readMessageSubject();
    await discussions.reply(id, withQuote(body, held), quotes, held?.attachment ? [...attachments, held.attachment] : attachments);
    logInfo(["frontend"], "a message was sent to the agent", { owner, subject: held !== null });
    if (readMessageSubject() === held) setMessageSubject(null);
    onPosted?.();
  };

  // DCC-FR-PVGX: a topic that was open before its question names its day.
  const questionSet = useQuestionSet(thread?.id ?? "");
  const asked = topicOfSet(topics, thread?.id ?? null, questionSet?.topicId);
  const from = asked ? dayWords(asked.startedAt, now ?? new Date()) : "";
  const questionOrigin =
    asked && from !== "Today" ? (
      <span className="dash-origin">
        From {from === "Yesterday" ? "yesterday" : from}
        <button type="button" className="dash-link" onClick={() => onDropTopic(asked)}>
          Not needed any more
        </button>
      </span>
    ) : null;

  const hiddenAt = visibleFrom > 0 ? comments[visibleFrom - 1].createdAt : null;
  const names = useMemo<StreamNames>(
    () => ({
      ...NAMES,
      agent,
      dayOf: (iso) => dayWords(iso, now ?? new Date()),
      cut: firstShownId !== null && head && hiddenAt ? { line: head, at: hiddenAt } : null,
    }),
    [agent, now, firstShownId, head, hiddenAt],
  );

  const block = identityBlockFor(discussions.identityError);
  if (!thread) return null;
  const beforeComment = (commentId: string) => {
    const before = placed.before.get(commentId) ?? [];
    const isNew = fresh?.from === commentId;
    if (before.length === 0 && !isNew) return null;
    return (
      <>
        {rowsNode(before, comments.find((c) => c.id === commentId)?.createdAt ?? null)}
        {isNew && <NewLine count={fresh.count} />}
      </>
    );
  };
  return (
    <ComposerPlaceholderContext.Provider value={placeholder}>
      <CommentExtrasProvider value={extras}>
        <ChangeCardProvider value={changeCard}>
        <PlanCardContext.Provider value={planCard}>
        <StreamNamesProvider value={names}>
          <DiscussionSurface
            key={thread.id}
            discussion={thread}
            owner={owner}
            variant="stream"
            agents={discussions.agents}
            identity={discussions.identity}
            identityBlock={block ? { message: block.message, route: block.route } : null}
            disabled={block !== null}
            focused
            visibleFrom={visibleFrom}
            beforeComment={beforeComment}
            messagesTail={
              <>
                {firstShownId === null && head}
                {rowsNode(placed.tail, comments[comments.length - 1]?.createdAt ?? null)}
                {current && (
                  <div className="dash-cards" data-testid="current-card">
                    <DecisionCard
                      key={current.inboxId}
                      inboxId={current.inboxId}
                      title={current.title}
                      commentId={null}
                      since={current.at ? new Date(current.at).toISOString() : null}
                      host={host}
                      onOpenEntry={onOpenEntry}
                      onClose={onCloseCurrent}
                    />
                  </div>
                )}
                {tail}
              </>
            }
            belowComposer={below}
            questionOrigin={questionOrigin}
            permanent
            error={discussions.errors[thread.id]}
            onReply={reply}
            onSetResolved={discussions.setResolved}
            composerAccessory={
              subject ? <SubjectChip label={subject.label} onRemove={() => setMessageSubject(null)} /> : undefined
            }
          />
        </StreamNamesProvider>
        </PlanCardContext.Provider>
        </ChangeCardProvider>
      </CommentExtrasProvider>
    </ComposerPlaceholderContext.Provider>
  );
}
