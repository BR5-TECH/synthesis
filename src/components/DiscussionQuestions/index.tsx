/**
 * Where the author answers a discussion agent that asked several things at once
 * (`../../../specifications/ui/DQA-discussion-question-answering.md`).
 *
 * The block sits between the conversation's message list and its composer, in
 * every presentation that renders a discussion (DQA-FR-NRZB). It is **outside
 * the discussion's history** until the author submits (DQA-FR-TVMH).
 *
 * The block itself is the application's one question block
 * (`../QuestionSet/index.tsx`, DQA-FR-HSBK). This host supplies what a
 * discussion's set owns (DQA-FR-RTWE): the agent that asked as the head
 * (DQA-FR-PDLN), the draft keyed by the set's id (DQA-FR-CBQK), the submission
 * of the discussion's own payload (DQA-FR-KDVU), and voice mode, which is a
 * discussion's alone (DQA-FR-CYVA).
 */
import { useMemo, useRef, type ReactNode } from "react";

import {
  recallAnswer,
  recallPage,
  recallRefusal,
  rememberAnswer,
  rememberPage,
  rememberRefusal,
} from "../../state/questionAnswerDrafts";
import {
  participantName,
  participantTitle,
  type PendingQuestionSet,
  type QuestionAnswerInput,
} from "../../types";
import { composeAnswers } from "./answers";
import { CommentMarkdown } from "../CommentMarkdown";
import { questionText } from "../../text/questionText";
import { noteQuestionShown } from "../../voice/voiceController";
import {
  forgetSpokenPage,
  noteSpokenPage,
  registerQuestionBlock,
  spokenPageOf,
} from "../../voice/voiceQuestions";
import {
  QuestionSetBlock,
  type QuestionSetDrafts,
  type QuestionSetVoice,
  type SetQuestion,
} from "../QuestionSet";
import { RemoteMark } from "../RemoteMark";

/** DQA-FR-WJTC: what the agent reads for a question that the author leaves to it. */
const LEAVE_REST = { label: "Just propose it", words: "You decide this. Propose it now." };

/**
 * DQA-FR-ZDHL: the description of an option, and whether the agent recommends
 * it. The mark is the word at the start of the recorded description, and the
 * row shows it in place of the word.
 */
function describe(description: string | null | undefined): Pick<SetQuestion["options"][number], "description" | "recommended"> {
  if (description === undefined || description === null) return { description };
  const text = questionText(description);
  const rest = text.replace(/^\s*recommended:\s*/i, "");
  if (rest === text) return { description: text };
  return { description: rest.charAt(0).toUpperCase() + rest.slice(1), recommended: true };
}

export interface DiscussionQuestionsProps {
  set: PendingQuestionSet;
  /** DQA-FR-KDVU: the whole ordered set of answers, in one call. */
  onSubmit: (answers: QuestionAnswerInput[]) => Promise<unknown>;
  /** DQA-FR-IPFD: the submission was accepted, so the block goes. */
  onSubmitted: () => void;
  /** DQA-FR-WKTP: how a typed refusal reads, rendered at the foot of the block. */
  describeError: (reason: string) => string;
  /** DCC-FR-PVGX: where the question comes from, beside the agent that asked. */
  origin?: ReactNode;
}

export function DiscussionQuestions({
  set,
  onSubmit,
  onSubmitted,
  describeError,
  origin,
}: DiscussionQuestionsProps) {
  // The newest set, read by voice mode at the moment it asks rather than when
  // the wiring was built.
  const setRef = useRef(set);
  setRef.current = set;

  // DQA-FR-JADB: every text the block renders, less any provider citation
  // marker and any spoken part. The recorded set, and the answer a submission
  // sends, are unchanged.
  const questions: SetQuestion[] = useMemo(
    () =>
      set.questions.map((question) => ({
        position: question.position,
        text: questionText(question.text),
        options: question.options.map((option) => ({
          position: option.position,
          label: questionText(option.value),
          ...describe(option.description),
        })),
      })),
    [set.questions],
  );

  // DQA-FR-CBQK: the draft is keyed by the set's id and the recorded position.
  const drafts: QuestionSetDrafts = {
    recall: (position) => recallAnswer(set.setId, position),
    remember: (position, answer) => rememberAnswer(set.setId, position, answer),
    recallRefusal: () => recallRefusal(set.setId),
    rememberRefusal: (text) => rememberRefusal(set.setId, text),
    recallPage: () => recallPage(set.setId),
    rememberPage: (page) => rememberPage(set.setId, page),
  };

  // DQA-FR-CYVA, VOM-FR-PINR: voice mode is a discussion's alone.
  const voice: QuestionSetVoice = useMemo(
    () => ({
      spokenPage: () => spokenPageOf(setRef.current.setId),
      notePage: (page) => noteSpokenPage(setRef.current.setId, page),
      forgetPage: () => forgetSpokenPage(setRef.current.setId),
      shown: (position, arrived) => {
        const current = setRef.current;
        const question = current.questions.find((q) => q.position === position);
        if (question) {
          noteQuestionShown(current.discussionId, current.setId, question, current.askedBy, arrived);
        }
      },
      register: (handle) =>
        registerQuestionBlock(setRef.current.discussionId, {
          setId: setRef.current.setId,
          isOpen: handle.isOpen,
          showing: () => {
            const position = handle.showing();
            return setRef.current.questions.find((q) => q.position === position) ?? null;
          },
          answer: handle.answer,
        }),
    }),
    [],
  );

  return (
    <QuestionSetBlock
      setKey={set.setId}
      questions={questions}
      drafts={drafts}
      // DQA-FR-MQZE: the block names the agent that asked.
      label={`Questions from ${participantName(set.askedBy)}`}
      asker={
        // DQA-FR-PDLN: the agent that asked, from the set's own recorded
        // participant snapshot. CTA-FR-KFUF, CTA-FR-KYPK: its title where the
        // snapshot carries one, and no line and no placeholder where it does not.
        <>
          <span className="discussion-questions__handle">{participantName(set.askedBy)}</span>
          <RemoteMark of={set.askedBy} />
          {participantTitle(set.askedBy) && (
            <span className="discussion-questions__title">{participantTitle(set.askedBy)}</span>
          )}
          {origin}
        </>
      }
      // DQA-FR-RGNX: what the request touches, on each page of the set.
      context={
        set.context ? <CommentMarkdown body={questionText(set.context)} className="discussion-questions__context" /> : undefined
      }
      leaveRest={set.context ? LEAVE_REST : undefined}
      compose={() => composeAnswers(set)}
      onSubmit={onSubmit}
      onSubmitted={onSubmitted}
      describeError={describeError}
      logFields={{ discussionId: set.discussionId }}
      voice={voice}
    />
  );
}
