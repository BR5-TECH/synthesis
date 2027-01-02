/**
 * The chronological group chat of one discussion
 * (`CVP-conversation-presentation.md` CVP-FR-32; `CMT-comments.md` CMT-FR-08,
 * CMT-FR-09, CMT-FR-10, CMT-FR-13, CMT-FR-48; `CTA-comment-agent-turns.md`
 * CTA-FR-ZOLW, CTA-FR-YOGW).
 *
 * Moved from the message list of `../CommentRail/ThreadCard.tsx` without change
 * to what a message says: the author line, the agent title, the quotes, the
 * Markdown body, the attachments, the Quote action, and the pending
 * contribution with its Cancel and its activity status.
 */
import { Fragment, useState } from "react";

import { Icon } from "../icons";
import { CommentAttachmentList } from "../CommentAttachments";
import { CommentMarkdown } from "../CommentMarkdown";
import { formatRelative } from "../ProjectPicker";
import { SavedActivityRow, ToolDisclosure } from "./ToolActivity";
import { AdvisorsListView, SynthesisLabel } from "./GroupMarks";
import { useAnswerFacts } from "./AnswerFacts";
import { answerStatus, LiveAnswer, LivePreview, useAnswerText } from "./LiveAnswer";
import { splitAroundBubble } from "./LiveBubble";
import { StopTurnButton } from "./TurnControls";
import type { AgentRoster } from "../agentTags";
import {
  discussionTaskId,
  isLocalParticipant,
  participantTitle,
  type AgentTurn,
  type Comment,
  type Discussion,
  type Participant,
  type TurnToolCall,
} from "../../types";
import type { PairedHalf } from "./questionPairs";
import {
  DescriptionsToggle,
  descriptionsOf,
  QuestionWithDescriptions,
} from "./OptionDescriptions";
import { SpokenOriginal } from "./SpokenOriginal";
import { useParticipantLabel } from "../../state/projectIdentity";
import { visibleBody } from "../../text/spokenPart";
import { RemoteMark } from "../RemoteMark";

/**
 * CVP-FR-32: whether this message is one the author wrote.
 *
 * Compared on the participant the backend stamped rather than on anything held
 * locally (CMT-FR-10). An agent is never the author's own, whatever it is
 * handled: a human logged in as `claude` and an agent handled `claude` must not
 * read identically.
 */
export function isOwnComment(
  author: Participant,
  identity: Participant | null | undefined,
): boolean {
  if (!identity || identity.kind !== "human" || author.kind !== "human") {
    return false;
  }
  // CMT-FR-ZCAE: a comment of the local participant is the author's own
  // whichever identity now labels it.
  return isLocalParticipant(author) || author.login === identity.login;
}

export interface DiscussionMessagesProps {
  discussion: Discussion;
  roster: AgentRoster;
  identity?: Participant | null;
  /** The two columns of the conversation tab read the author's own from the trailing side. */
  embedded: boolean;
  pairing: ReadonlyMap<string, PairedHalf>;
  pendingTurns: readonly AgentTurn[];
  /** CTA-FR-BJWN: each pending row's tool list, keyed by the turn it reads. */
  toolCallsByRow?: ReadonlyMap<string, readonly TurnToolCall[]>;
  onCancelTurn: (turnId: string) => void;
  /** DLC-FR-WQTB: what stands after the pending contribution of a turn, outside its live region. */
  afterTurn?: (turnId: string) => React.ReactNode;
  /** Absent where the composer is absent, so no control does visibly nothing. */
  onQuote?: (commentId: string, host: HTMLElement | null) => void;
  authorOf: (commentId: string) => string;
  /** The thread's own actions, carried by the message the thread opens with. */
  threadActions: React.ReactNode;
  beforeComment?: (commentId: string, index: number) => React.ReactNode;
  visibleFrom: number;
  /** The unread divider of a first-unread that is not a comment, drawn after the last one. */
  afterComments?: React.ReactNode;
  /** CVP-FR-TGPV: the live bubble of voice mode, after the comments. */
  liveBubble?: React.ReactNode;
  footer: React.ReactNode;
}

export function DiscussionMessages({
  discussion: thread,
  roster,
  identity,
  embedded,
  pairing,
  pendingTurns,
  toolCallsByRow,
  onCancelTurn,
  afterTurn,
  onQuote,
  authorOf,
  threadActions,
  beforeComment,
  visibleFrom,
  afterComments,
  liveBubble,
  footer,
}: DiscussionMessagesProps) {
  const participantLabel = useParticipantLabel();
  // DQA-FR-UHXW: which question comments show their descriptions, held for
  // this rendering alone. DQA-FR-XRLK: none does until the reader asks.
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const toggle = (commentId: string) =>
    setExpanded((standing) => {
      const next = new Set(standing);
      if (!next.delete(commentId)) next.add(commentId);
      return next;
    });
  // CVP-FR-TGPV: a turn that the speech registered shows below the live bubble.
  const split = splitAroundBubble(pendingTurns, Boolean(liveBubble));
  const last = thread.comments[thread.comments.length - 1];
  const pendingRow = (turn: AgentTurn) => (
    <Fragment key={turn.agentId}>
      <PendingMessage
        turn={turn}
        last={last}
        roster={roster}
        calls={toolCallsByRow?.get(turn.id)}
        onCancel={onCancelTurn}
      />
      {afterTurn?.(turn.id)}
    </Fragment>
  );

  return (
    <>
      {thread.comments.map((comment, index) => (
        <Fragment key={comment.id}>
          {beforeComment?.(comment.id, index)}
          {index >= visibleFrom && (
            <div
              className="comment"
              data-comment-id={comment.id}
              /* CVP-FR-32: a message the author wrote reads from the trailing
                 side and everything said to them from the leading side, human
                 and agent alike. */
              data-own={embedded && isOwnComment(comment.author, identity)}
              /* DQA-FR-FBWO: which half of a submitted exchange this is. */
              data-pair={pairing.get(comment.id)}
            >
              <div className="comment__head">
                <span
                  className="comment__author"
                  data-agent={comment.author.kind === "agent"}
                >
                  {/* CMT-FR-10. `kit.css` `.comment__title::before` carries a
                      hidden copy of this marker, so the two must stay in step. */}
                  {comment.author.kind === "agent" && "✦ "}
                  {participantLabel(comment.author)}
                </span>
                <RemoteMark of={comment.author} />
                <span className="comment__time" title={comment.createdAt}>
                  {formatRelative(comment.createdAt)}
                </span>
                {/* DQA-FR-MDMU, CMT-FR-KUPP: a described question carries the
                    control that shows its descriptions, resolved or not. */}
                {descriptionsOf(comment).length > 0 && (
                  <DescriptionsToggle
                    className="comment__descriptions-toggle"
                    expanded={expanded.has(comment.id)}
                    onToggle={() => toggle(comment.id)}
                  />
                )}
                {/* CMT-FR-12 / DQA-FR-VJHT: Quote goes wherever the composer
                    goes. */}
                {onQuote && (
                  <button
                    className="btn btn--ghost btn--icon-xs comment__quote-button"
                    // Position in the thread, not just the author: two messages
                    // by one person would otherwise share a name (CMT-FR-35).
                    aria-label={`Quote comment ${index + 1} by ${participantLabel(comment.author)}`}
                    title="Quote"
                    // Without this the button's mousedown collapses the
                    // selection before the click lands.
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={(e) =>
                      onQuote(comment.id, e.currentTarget.closest(".comment"))
                    }
                  >
                    <Icon.Quote size={12} />
                  </button>
                )}
                {/* CMT-FR-15 / CMT-FR-16: the thread's own menu, carried by the
                    message the thread opens with. */}
                {index === 0 && threadActions}
              </div>
              {/* CTA-FR-YOGW: the role the agent answered under, from that
                  comment's own participant and from nowhere else. */}
              {/* CVP-FR-OMAS: the Synthesis label of an agent group. */}
              <SynthesisLabel attachments={comment.attachments} />
              {participantTitle(comment.author) && (
                <div className="comment__title" data-testid="comment-agent-title">
                  {participantTitle(comment.author)}
                </div>
              )}
              {comment.quotes.map((q, i) => (
                <div key={i} className="comment__quoted">
                  ❝ {authorOf(q.commentId)}: {q.excerpt}
                </div>
              ))}
              {/* AGT-FR-29: a tag that matches an enrolled agent is rendered
                  distinguishably. One that matches nobody stays ordinary text. */}
              {expanded.has(comment.id) && descriptionsOf(comment).length > 0 ? (
                <QuestionWithDescriptions
                  body={comment.body}
                  descriptions={descriptionsOf(comment)}
                  roster={roster}
                />
              ) : (
                <CommentMarkdown body={visibleBody(comment.body)} agentRoster={roster} diagrams />
              )}
              {/* CMT-FR-HCVB: what the author said, under the translation. */}
              <SpokenOriginal comment={comment} />
              <Facts comment={comment} />
              {/* CMT-FR-48: below the body, an image as a thumbnail and anything
                  else as a named chip. */}
              <CommentAttachmentList
                threadId={thread.id}
                taskId={discussionTaskId(thread)}
                author={comment.author}
                attachments={comment.attachments}
              />
            </div>
          )}
          {/* CTA-FR-RFQB / CVP-FR-NMVH: the saved activity row follows the
              comment and its Advisors list, on the side of the comment. */}
          {index >= visibleFrom && (
            <SavedActivityRow
              comment={comment}
              own={embedded && isOwnComment(comment.author, identity)}
              targetKind={thread.target.kind}
            />
          )}
        </Fragment>
      ))}
      {afterComments}

      {/* CTA-FR-ZOLW: each outstanding turn renders as a pending contribution
          attributed to the agent it is waiting on, in the position its answer
          will take, with a control that cancels it. */}
      {split.before.map(pendingRow)}
      {liveBubble}
      {split.after.map(pendingRow)}
      {footer}
    </>
  );
}

/** CTA-FR-ZOLW: one turn that did not answer yet, in the shape of a comment. */
function PendingMessage({
  turn,
  last,
  roster,
  calls = [],
  onCancel,
}: {
  turn: AgentTurn;
  last: Comment | undefined;
  roster: AgentRoster;
  calls?: readonly TurnToolCall[];
  onCancel: (turnId: string) => void;
}) {
  const text = useAnswerText(turn, last);
  return (
    <div
      className="comment comment--pending"
      data-own={false}
      data-testid="comment-pending"
      data-turn-id={turn.id}
      aria-live="polite"
    >
      <div className="comment__head">
        <span className="comment__author" data-agent="true">
          ✦ {turn.nickname}
        </span>
        <RemoteMark of={turn} />
        <StopTurnButton testId="comment-pending-cancel" onStop={() => onCancel(turn.id)} />
      </div>
      {/* CTA-FR-YSNS */}
      <LiveAnswer text={text} roster={roster} />
      <LivePreview turnId={turn.id} />
      {/* CTA-FR-XMCQ / CTA-FR-FBJR: the activity status, worded as a
          participant who has been asked something and has not answered yet.
          CTA-FR-GGYJ: a disclosure of the tool list once a call was made. */}
      <div
        className="comment__body comment__body--pending"
        data-testid="comment-pending-status"
      >
        {calls.length > 0 ? (
          <ToolDisclosure
            label={answerStatus(turn, text)}
            calls={calls}
            testId="comment-pending-toggle"
          />
        ) : (
          answerStatus(turn, text)
        )}
      </div>
      {/* CTA-FR-QXXR / CVP-FR-HRGH: what Meta asked and what its advisors
          said, while Meta works on. */}
      {(turn.advisorRounds?.length ?? 0) > 0 && (
        <AdvisorsListView
          attachment={{ rounds: turn.advisorRounds }}
          driver={turn.nickname}
        />
      )}
    </div>
  );
}

/** MMU-FR-XWVQ, DDS-FR-CPHW. */
function Facts({ comment }: { comment: Comment }) {
  const { controls, panel } = useAnswerFacts([comment]);
  if (!comment.facts?.usage && !comment.facts?.usedMemory?.length) return null;
  return (
    <>
      <div className="answer-facts">{controls}</div>
      {panel}
    </>
  );
}
