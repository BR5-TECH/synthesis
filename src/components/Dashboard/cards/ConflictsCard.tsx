/**
 * The card of the conflicts (`DCC-decision-cards.md` DCC-FR-NLUZ): one row for each
 * thing that two people changed, with the answer of the agent, and one act that
 * takes all of its answers.
 */
import { showConflicts } from "../../../state/conflictRoutes";
import { answered, isOpen, takeAnswersOfAgent, useConflicts } from "../../../state/conflicts";
import { answerWords, headOf, questionOf } from "../../Conflicts/model";
import { useConflictAgent } from "../../Conflicts/useConflictAgent";
import { OpenCard } from "./CardParts";
import type { WorkCardProps } from "./FactoryCards";

export function ConflictsCard({ onDecided, onClose }: Pick<WorkCardProps, "onDecided" | "onClose">) {
  const { list, busy, refused } = useConflicts();
  const agent = useConflictAgent();
  const open = (list?.conflicts ?? []).filter(isOpen);
  const answers = agent ? answered(list) : [];
  const isBusy = answers.some((c) => busy.has(c.id));
  return (
    <OpenCard
      title={list ? headOf(list) : "Conflicts"}
      onClose={onClose}
      testId="card-conflicts"
      error={open.some((c) => refused.has(c.id)) ? "One answer could not be saved. Open the conflicts to see why." : null}
      actions={
        <>
          {answers.length > 0 && (
            <button
              type="button"
              className="btn btn--primary btn--sm"
              disabled={isBusy}
              onClick={() => void takeAnswersOfAgent().then((saved) => saved && onDecided?.())}
            >
              {answers.length === 1 ? "Use the answer" : `Use the ${answers.length} answers`}
            </button>
          )}
          <button
            type="button"
            className={`btn btn--sm ${answers.length > 0 ? "btn--ghost" : "btn--primary"}`}
            onClick={() => showConflicts()}
          >
            Open the conflicts
          </button>
        </>
      }
    >
      <ul className="dash-edits">
        {open.map((conflict) => (
          <li key={conflict.id}>
            <button type="button" onClick={() => showConflicts(conflict.id)}>
              <span>{questionOf(conflict, list?.plan)}</span>
              <em>{(agent && answerWords(conflict, list?.plan ?? [])) || "needs your answer"}</em>
            </button>
          </li>
        ))}
      </ul>
    </OpenCard>
  );
}
