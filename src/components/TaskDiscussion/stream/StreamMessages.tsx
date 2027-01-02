/**
 * The task discussion column's transcript
 * (`../../../../specifications/ui/DDS-task-discussion.md` DDS-FR-ZMXQ,
 * DDS-FR-NDSA, DDS-FR-TGWY).
 *
 * One centred content column holding the items `./streamItems.ts` derives. The
 * measure is one rule and there is no second layout: `min(820px, 100% - 28px)`
 * is 820 pixels on a wide panel and the panel less its gutters on a narrow one,
 * centred either way (DDS-FR-ZMXQ). The stylesheet carries it.
 *
 * What this module owns is the order, the dividers, and the transient row. Every
 * form the column draws lives in a file of its own beside this one.
 */
import { Fragment } from "react";

import { MessageBlock } from "./MessageBlock";
import { QuestionCard } from "./QuestionCard";
import { ChangeRow } from "./ChangeRow";
import { useChangeCard, useStreamNames } from "./commentExtras";
import { NewTaskCard } from "./NewTaskCard";
import { NewChangeCard } from "../../OpenSpecChange/NewChangeCard";
import { ChangeActionCard } from "../../OpenSpecChange/ChangeActionCard";
import { questionCardOf } from "./questionParse";
import { coveredBy, streamItems, type StreamItem } from "./streamItems";
import { SavedActivityRow, ToolDisclosure } from "../../discussion/ToolActivity";
import { AdvisorsListView } from "../../discussion/GroupMarks";
import { answerStatus, LiveAnswer, LivePreview, useAnswerText } from "../../discussion/LiveAnswer";
import { splitAroundBubble } from "../../discussion/LiveBubble";
import { StopTurnButton } from "../../discussion/TurnControls";
import type { AgentRoster } from "../../agentTags";
import type { AgentTurn, Comment, DiscussionTarget, TurnToolCall } from "../../../types";
import type { PairedHalf } from "../../discussion/questionPairs";
import { RemoteMark } from "../../RemoteMark";

export interface StreamMessagesProps {
  comments: readonly Comment[];
  pairing: ReadonlyMap<string, PairedHalf>;
  isOwn: (comment: Comment) => boolean;
  roster: AgentRoster;
  threadId: string;
  taskId?: string;
  /** PVC-FR-PXOE: the target kind of the conversation, for the saved activity rows. */
  targetKind?: DiscussionTarget["kind"];
  /** DDS-FR-CLBK: the head of a long discussion is folded above this index. */
  visibleFrom: number;
  /** DDS-FR-CLBK / DDS-FR-GKMT: the fold row and the unread divider. */
  beforeComment?: (commentId: string, index: number) => React.ReactNode;
  onQuote?: (commentId: string, host: HTMLElement | null) => void;
  authorOf: (commentId: string) => string;
  /** CMT-FR-15: the thread's menu, carried by the message it opens with. */
  threadActions?: React.ReactNode;
  /** CTA-FR-ZOLW: the turns still outstanding, in the position their answer takes. */
  pendingTurns: readonly AgentTurn[];
  /** CTA-FR-BJWN: each pending row's tool list, keyed by the turn it reads. */
  toolCallsByRow?: ReadonlyMap<string, readonly TurnToolCall[]>;
  onCancelTurn: (turnId: string) => void;
  /** DLC-FR-WQTB: what stands after the pending contribution of a turn, outside its live region. */
  afterTurn?: (turnId: string) => React.ReactNode;
  /** What stands after the last comment and before the pending rows. */
  afterComments?: React.ReactNode;
  /** CVP-FR-TGPV: the live bubble of voice mode, after the comments. */
  liveBubble?: React.ReactNode;
  /**
   * CTA-FR-MGVJ / CTA-FR-ARBB: what a turn left behind, at the foot of the
   * column rather than beside it, so it takes the content column's own measure
   * (DDS-FR-ZMXQ) like everything else the transcript holds.
   */
  footer?: React.ReactNode;
}

export function StreamMessages(props: StreamMessagesProps) {
  const names = useStreamNames();
  const positions = new Map(props.comments.map((c, at) => [c.id, at]));

  /**
   * DDS-FR-CLBK / DDS-FR-GKMT: what the host draws above a comment — the fold
   * row, and the unread divider.
   *
   * Asked for every comment up front, because grouping has to know. Two messages
   * by one author merge into a block (DDS-FR-QJFE) and a block has one edge, so
   * a run that closed over the reading position would lose it with nothing to
   * show that it had.
   */
  const marks = new Map<string, React.ReactNode>();
  props.comments.forEach((comment, at) => {
    const node = props.beforeComment?.(comment.id, at);
    if (node) marks.set(comment.id, node);
  });

  const items = streamItems({
    comments: props.comments,
    pairing: props.pairing,
    isOwn: props.isOwn,
    visibleFrom: props.visibleFrom,
    breakBefore: new Set(marks.keys()),
    dayOf: names?.dayOf,
    namedDay: names?.cut?.at,
  });

  const openingId = props.comments[0]?.id;
  /** Which marks this pass has already placed (see the render below). */
  const drawn = new Set<string>();

  // CVP-FR-TGPV: a turn that the speech registered shows below the live bubble.
  const liveBubble = props.liveBubble;
  const split = splitAroundBubble(props.pendingTurns, Boolean(liveBubble));
  const last = props.comments[props.comments.length - 1];
  const pendingRow = (turn: AgentTurn) => (
    <Fragment key={turn.agentId}>
      <PendingRow
        turn={turn}
        last={last}
        roster={props.roster}
        calls={props.toolCallsByRow?.get(turn.id)}
        onCancel={props.onCancelTurn}
      />
      {props.afterTurn?.(turn.id)}
    </Fragment>
  );

  return (
    <div className="dds-stream" data-testid="dds-stream">
      <div className="dds-stream__column">
        {names?.cut?.line}
        {items.map((item) => (
          <Fragment key={item.key}>
            {/* One comment can produce two items — a block for its body and a
                row for the change it announces — and the mark above it belongs
                to the comment rather than to either, so it is drawn once, above
                the first of them. */}
            {coveredBy(item).map((id) => {
              if (!marks.has(id) || drawn.has(id)) return null;
              drawn.add(id);
              return <Fragment key={`mark:${id}`}>{marks.get(id)}</Fragment>;
            })}
            <StreamRow
              item={item}
              props={props}
              openingId={openingId}
              positions={positions}
            />
          </Fragment>
        ))}

        {props.afterComments}

        {/* CTA-FR-ZOLW: a turn that has not answered yet, in the position its
            answer will take. DDS-FR-TGWY: a dot and one lowercase word, and the
            message that arrives replaces this row rather than landing below it —
            which it does because the turn is gone the moment the comment lands.
            One row for each agent (CTA-FR-ZOLW), so the row is keyed by the
            agent and stays in place while a newer turn of that agent runs. */}
        {split.before.map(pendingRow)}
        {liveBubble}
        {split.after.map(pendingRow)}

        {props.footer}
      </div>
    </div>
  );
}

/** CTA-FR-ZOLW, DDS-FR-TGWY: one turn that did not answer yet. */
function PendingRow({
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
  const names = useStreamNames();
  const text = useAnswerText(turn, last);
  const status = answerStatus(turn, text).toLowerCase().replace(/…$/, "");
  return (
    <div className="dds-message" data-testid="dds-transient" data-turn-id={turn.id} aria-live="polite">
      <div className="dds-message__head">
        <span className="dds-message__author" data-agent="true">
          {names?.agentMark}
          {turn.nickname}
        </span>
        <RemoteMark of={turn} />
        {/* CTA-FR-VHOY: no timestamp — there is nothing to stamp yet. */}
      </div>
      {/* CTA-FR-YSNS */}
      <LiveAnswer text={text} roster={roster} className="dds-message__body" />
      <LivePreview turnId={turn.id} />
      <div className="dds-pending-foot">
        <div className="dds-transient" data-testid="dds-transient-status">
          <span className="dds-transient__dot" aria-hidden="true" />
          {/* CTA-FR-GGYJ: a disclosure of the tool list once a call was made. */}
          {calls.length > 0 ? (
            <ToolDisclosure className="dds-transient__word" label={status} calls={calls} testId="dds-transient-toggle" />
          ) : (
            <span className="dds-transient__word">{status}</span>
          )}
        </div>
        <StopTurnButton testId="dds-transient-cancel" onStop={() => onCancel(turn.id)} />
      </div>
      {/* CTA-FR-QXXR / CVP-FR-HRGH: what Meta asked and what its advisors said,
          while Meta works on. */}
      {(turn.advisorRounds?.length ?? 0) > 0 && (
        <AdvisorsListView attachment={{ rounds: turn.advisorRounds }} driver={turn.nickname} />
      )}
    </div>
  );
}

function StreamRow({
  item,
  props,
  openingId,
  positions,
}: {
  item: StreamItem;
  props: StreamMessagesProps;
  openingId: string | undefined;
  positions: ReadonlyMap<string, number>;
}) {
  const changeCard = useChangeCard();
  const quoteNames = (comments: readonly Comment[]) =>
    comments.flatMap((c) => c.quotes ?? []).map((quote) => props.authorOf(quote.commentId)).join("\u0000");
  // CMT-FR-15 / CMT-FR-HQNV: the thread's actions belong to the comment the
  // thread opens with, whichever form that comment took.
  const opens =
    openingId !== undefined && coveredBy(item).includes(openingId);

  if (item.kind === "date") {
    // DDS-FR-NDSA: a hairline, a lowercase label, a hairline.
    return (
      <div className="dds-day" data-testid="dds-day-divider">
        <span className="dds-day__rule" aria-hidden="true" />
        <span className="dds-day__label">{item.label}</span>
        <span className="dds-day__rule" aria-hidden="true" />
      </div>
    );
  }

  // DCR-FR-RDLK: the new-task card, below the comment that carries it.
  if (item.kind === "newTask") {
    return (
      <NewTaskCard
        reference={item.reference}
        comment={item.comment}
        comments={props.comments}
        pendingTurns={props.pendingTurns}
      />
    );
  }

  // OCW-FR-BGDN: the new-change card, below the comment that carries it.
  if (item.kind === "newChange") {
    return (
      <NewChangeCard
        reference={item.reference}
        comment={item.comment}
        comments={props.comments}
      />
    );
  }

  // OCW-FR-QCPB: the request card, below the comment that carries it.
  if (item.kind === "changeAction") {
    return <ChangeActionCard reference={item.reference} comment={item.comment} />;
  }

  if (item.kind === "change") {
    // DCC-FR-UFFJ: the Dashboard conversation draws the card of the edits.
    const card =
      changeCard && item.reference.kind === "promptProposal" ? changeCard(item.comment, item.reference.proposalId) : null;
    if (card !== null) return <>{card}</>;
    return (
      <ChangeRow
        reference={item.reference}
        createdAt={item.comment.createdAt}
      />
    );
  }

  if (item.kind === "question") {
    const card = questionCardOf(
      item.question.body,
      item.answer?.body ?? null,
    );
    // DQA-FR-TSJD: a body this reader cannot read loses the grouping and
    // nothing else — the two comments still render, as ordinary messages.
    if (card === null) {
      return (
        <>
          <MessageBlock
            comments={[item.question]}
            own={false}
            roster={props.roster}
            threadId={props.threadId}
            taskId={props.taskId}
            targetKind={props.targetKind}
            onQuote={props.onQuote}
            firstIndex={positions.get(item.question.id) ?? 0}
            authorOf={props.authorOf}
            quoteNames={quoteNames([item.question])}
          />
          {item.answer && (
            <MessageBlock
              comments={[item.answer]}
              own={props.isOwn(item.answer)}
              roster={props.roster}
              threadId={props.threadId}
              taskId={props.taskId}
              targetKind={props.targetKind}
              onQuote={props.onQuote}
              firstIndex={positions.get(item.answer.id) ?? 0}
              authorOf={props.authorOf}
              quoteNames={quoteNames([item.answer])}
            />
          )}
        </>
      );
    }
    return (
      <>
        <QuestionCard
          card={card}
          question={item.question}
          answer={item.answer}
          roster={props.roster}
          onQuote={props.onQuote}
          index={positions.get(item.question.id) ?? 0}
          /* CMT-FR-15: a discussion whose first comment is a submitted question
             carries the thread's own actions on that card, exactly as one opening
             with plain talk carries them on its block. */
          actions={opens ? props.threadActions : undefined}
        />
        {/* CMS-FR-TXRB / CTA-FR-RFQB: the first question of a submitted set
            carries the Advisors list and the tool list of the turn that asked. */}
        <QuestionMarks question={item.question} targetKind={props.targetKind} />
      </>
    );
  }

  return (
    <MessageBlock
      comments={item.comments}
      own={item.own}
      roster={props.roster}
      threadId={props.threadId}
      taskId={props.taskId}
      targetKind={props.targetKind}
      onQuote={props.onQuote}
      firstIndex={positions.get(item.comments[0].id) ?? 0}
      authorOf={props.authorOf}
      quoteNames={quoteNames(item.comments)}
      actions={opens ? props.threadActions : undefined}
    />
  );
}


/**
 * CMS-FR-TXRB / CTA-FR-RFQB / CVP-FR-HRGH: the Advisors list and the saved tool
 * list that a question card carries, under the card.
 */
function QuestionMarks({
  question,
  targetKind,
}: {
  question: Comment;
  targetKind?: DiscussionTarget["kind"];
}) {
  const advisors = question.attachments.filter((a) => a.kind === "advisors");
  return (
    <>
      {advisors.map((a, i) => (
        <AdvisorsListView
          key={i}
          attachment={a}
          driver={question.author.kind === "agent" ? question.author.handle : undefined}
        />
      ))}
      <SavedActivityRow comment={question} variant="stream" targetKind={targetKind} />
    </>
  );
}
