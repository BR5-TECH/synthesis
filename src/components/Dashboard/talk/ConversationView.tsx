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
import type { AttachmentInput, Comment, CommentQuote } from "../../../types";
import type { DecisionEntry, Topic } from "../../../types/conversation";
import { identityBlockFor } from "../../../hooks/useComments";
import { DiscussionSurface } from "../../discussion";
import { ComposerPlaceholderContext } from "../../discussion/composerPlaceholder";
import { SubjectChip } from "../../discussion/SubjectChip";
import { ChangeCardProvider, CommentExtrasProvider, StreamNamesProvider, type StreamNames } from "../../DraftDiscussion/stream/commentExtras";
import { useFactoryCards } from "../../Factory/floor/useFactoryCards";
import { AgentMark } from "../AgentMark";
import { clockOf, DecidedCard } from "../cards/CardParts";
import { DecisionCard, type CardHost } from "../cards/DecisionCard";
import { EditsCard, type EditReference } from "../cards/EditsCard";
import type { Conversation } from "./useConversation";
import { topicOfSet } from "./RestParts";
import { createdDocuments, dayWords, looseEntries, placeEntries } from "./talkModel";

/** DSH-FR-SFTB: a decision of another surface, as one quiet line. */
function QuietEntry({ entry, onOpen }: { entry: DecisionEntry; onOpen: (entry: DecisionEntry) => void }) {
  const at = entry.words.indexOf(entry.subject.name);
  const opens = entry.subject.ref !== null && at >= 0;
  return (
    <p className="dash-event" data-testid="decision-line">
      {opens ? (
        <>
          {entry.words.slice(0, at)}
          <button type="button" className="dash-link" onClick={() => onOpen(entry)}>
            {entry.subject.name}
          </button>
          {entry.words.slice(at + entry.subject.name.length)}
        </>
      ) : (
        entry.words
      )}
    </p>
  );
}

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
}: ConversationViewProps) {
  const { thread, discussions, entries } = conversation;
  const subject = useMessageSubject();
  const comments = useMemo(() => thread?.comments ?? [], [thread]);
  const shown = useMemo(() => comments.slice(visibleFrom), [comments, visibleFrom]);
  const firstShownId = shown[0]?.id ?? null;
  const cutTime = visibleFrom > 0 ? Date.parse(comments[visibleFrom - 1].createdAt) : null;

  const threadId = thread?.id ?? null;
  const placed = useMemo(() => {
    const loose = looseEntries(entries, comments, threadId).filter((e) => cutTime === null || Date.parse(e.at) > cutTime);
    return placeEntries(loose, shown);
  }, [entries, comments, shown, cutTime, threadId]);
  /** A decision on a card that the author opened here shows as its card, and another one as a line. */
  const entryNode = (entry: DecisionEntry) =>
    entry.discussionId === thread?.id && entry.inboxId ? (
      <DecidedCard key={entry.id} entry={entry} onOpen={onOpenEntry} />
    ) : (
      <QuietEntry key={entry.id} entry={entry} onOpen={onOpenEntry} />
    );

  const factoryCards = useFactoryCards({
    thread: thread?.id ?? null,
    surface: "floor",
    factory: host.state,
    plan: host.plan,
    onDiscuss: host.onDiscuss,
    onChanged: host.onChanged,
  });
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
            <p key={path} className="dash-event" data-testid="created-document">
              New document{" "}
              <button type="button" className="dash-link" onClick={() => host.onShow({ kind: "document", path })}>
                {path}
              </button>
            </p>
          ))}
          {work}
          {decided.map((entry) => (
            <DecidedCard key={entry.id} entry={entry} onOpen={onOpenEntry} />
          ))}
        </>
      );
      if (cards.length === 0) return others || null;
      return (
        <div className="dash-cards">
          {cards.map((card) => (
            <DecisionCard key={card.inboxId} inboxId={card.inboxId} title={card.title} commentId={comment.id} since={comment.createdAt} host={host} onOpenEntry={onOpenEntry} />
          ))}
          {others}
        </div>
      );
    },
    [factoryCards, entries, host, onOpenEntry],
  );
  // DCC-FR-XVCS: the edits of one comment make one card, at the first of its rows.
  const changeCard = useCallback(
    (comment: Comment, proposalId: string): ReactNode => {
      const references: EditReference[] = comment.attachments.flatMap((a) =>
        a.kind === "promptProposal" ? [{ proposalId: a.proposalId, artifactId: a.artifactId, path: a.path }] : [],
      );
      if (references[0]?.proposalId !== proposalId) return <></>;
      return (
        <EditsCard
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
      );
    },
    [host],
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
      dayOf: (iso) => dayWords(iso, now ?? new Date()),
      cut: firstShownId !== null && head && hiddenAt ? { line: head, at: hiddenAt } : null,
    }),
    [now, firstShownId, head, hiddenAt],
  );

  const block = identityBlockFor(discussions.identityError);
  if (!thread) return null;
  const beforeComment = (commentId: string) => {
    const before = placed.before.get(commentId) ?? [];
    return before.length === 0 ? null : <>{before.map(entryNode)}</>;
  };
  return (
    <ComposerPlaceholderContext.Provider value={placeholder}>
      <CommentExtrasProvider value={extras}>
        <ChangeCardProvider value={changeCard}>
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
                {placed.tail.map(entryNode)}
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
        </ChangeCardProvider>
      </CommentExtrasProvider>
    </ComposerPlaceholderContext.Provider>
  );
}
