/**
 * The card of a request question (`DCC-decision-cards.md` DCC-FR-XHZO): the
 * questions about a request from outside, which the author answers here where the
 * source did not. The set is the one of the thread of the request.
 */
import { useQuestionSet } from "../../../state/questionSets";
import { openFactoryTab } from "../../../state/factoryTabs";
import { DiscussionQuestions } from "../../DiscussionQuestions";
import { submitQuestionAnswers } from "../../DiscussionQuestions/submit";
import { commentErrorMessage } from "../../discussion/messages";
import { OpenCard } from "./CardParts";
import type { WorkCardProps } from "./FactoryCards";

export function RequestCard({ item, onDecided, onClose }: Pick<WorkCardProps, "item" | "onDecided" | "onClose">) {
  const request = item.request;
  const set = useQuestionSet(request?.discussionId ?? null);
  if (!request) return null;
  return (
    <OpenCard
      title={`Questions about ${item.title}`}
      facts={item.from ? [["From", item.from]] : []}
      onClose={onClose}
      testId="card-request"
      note={`${item.from ?? "The sender"} can also answer`}
      actions={
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          onClick={() => openFactoryTab({ kind: "request", requestId: request.id }, item.title)}
        >
          Open the request
        </button>
      }
    >
      {set ? (
        <DiscussionQuestions
          set={set}
          onSubmit={(answers) => submitQuestionAnswers(request.discussionId, set.setId, answers)}
          onSubmitted={onDecided}
          describeError={commentErrorMessage}
        />
      ) : (
        <p className="dash-card__text">Reading the questions…</p>
      )}
    </OpenCard>
  );
}
