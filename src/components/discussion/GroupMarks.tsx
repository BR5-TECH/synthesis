/**
 * What a comment of an agent group shows (`CVP-conversation-presentation.md`
 * CVP-FR-OMAS, CVP-FR-HRGH, CVP-FR-VPKO, CVP-FR-LCSG): the **Synthesis** label
 * in its header and the collapsed **Advisors** list under its body. Both are read
 * from the attachments the comment is stored with.
 */
import { useId, useState } from "react";

import { Icon } from "../icons";
import type { AdvisorEntry, AdvisorRound, AdvisorsList, Attachment } from "../../types";

/** CVP-FR-OMAS: whether a comment is the Synthesis of an agent group. */
export function isSynthesis(attachments: readonly Attachment[]): boolean {
  return attachments.some((a) => a.kind === "synthesis");
}

/** CVP-FR-OMAS: the label beside the author's handle. */
export function SynthesisLabel({ attachments }: { attachments: readonly Attachment[] }) {
  if (!isSynthesis(attachments)) return null;
  return (
    <span className="comment__label t-eyebrow" data-testid="comment-synthesis-label">
      Synthesis
    </span>
  );
}

const REASON_TEXT: Record<NonNullable<AdvisorEntry["reason"]>, string> = {
  timed_out: "timed out",
  failed: "failed",
  cancelled: "cancelled",
};

/** CMS-FR-KVDV: the rounds of a list, a list stored before rounds as one round. */
export function roundsOf(list: Pick<AdvisorsList, "rounds" | "advisors">): AdvisorRound[] {
  if (list.rounds && list.rounds.length > 0) return list.rounds;
  if (list.advisors && list.advisors.length > 0) return [{ question: "", advisors: list.advisors }];
  return [];
}

/** CVP-FR-HRGH: the number of distinct advisors over all rounds. */
function advisorCount(rounds: readonly AdvisorRound[]): number {
  return new Set(rounds.flatMap((round) => round.advisors.map((a) => a.handle))).size;
}

/** CVP-FR-VPKO: the handle of an advisor and, where it has one, its role. */
function AdvisorName({ advisor }: { advisor: AdvisorEntry }) {
  return (
    <span className="advisors__name">
      <span className="advisors__handle">@{advisor.handle}</span>
      {advisor.title && (
        <span className="advisors__role" data-testid="advisor-role">
          {advisor.title}
        </span>
      )}
    </span>
  );
}

/** CVP-FR-VPKO: one advisor of a round. */
function AdvisorRow({ advisor }: { advisor: AdvisorEntry }) {
  if (advisor.state === "skipped") {
    return (
      <li className="advisors__entry" data-testid="advisor-entry" data-state="skipped">
        <AdvisorName advisor={advisor} />
        <span className="advisors__reason" data-testid="advisor-reason">
          skipped: {advisor.reason ? REASON_TEXT[advisor.reason] : "not finished"}
        </span>
      </li>
    );
  }
  const points = advisor.points ?? [];
  const questions = advisor.questions ?? [];
  return (
    <li className="advisors__entry" data-testid="advisor-entry" data-state="finished">
      <AdvisorName advisor={advisor} />
      {points.length > 0 && (
        <div className="advisors__part" data-testid="advisor-points">
          <div className="advisors__label">Important points</div>
          <ul>
            {points.map((point, i) => (
              <li key={i}>{point}</li>
            ))}
          </ul>
        </div>
      )}
      {questions.length > 0 && (
        <div className="advisors__part" data-testid="advisor-questions">
          <div className="advisors__label">Suggests asking you</div>
          <ul>
            {questions.map((question, i) => (
              <li key={i}>{question}</li>
            ))}
          </ul>
        </div>
      )}
    </li>
  );
}

/**
 * CVP-FR-VPKO: one call of the advisors tool. What Meta asked comes first, so
 * each answer below reads as an answer to it.
 */
function RoundSection({ round, driver }: { round: AdvisorRound; driver?: string }) {
  return (
    <li className="advisors__round" data-testid="advisor-round">
      {round.question.trim() !== "" && (
        <div className="advisors__ask" data-testid="advisor-round-question">
          <div className="advisors__label">{driver ? `@${driver} asked` : "Asked"}</div>
          <p className="advisors__question">{round.question}</p>
        </div>
      )}
      <ul className="advisors__entries">
        {round.advisors.map((advisor) => (
          <AdvisorRow key={advisor.handle} advisor={advisor} />
        ))}
      </ul>
    </li>
  );
}

export interface AdvisorsListViewProps {
  /** The stored attachment, or the rounds of a running Meta turn (CTA-FR-QXXR). */
  attachment: Pick<AdvisorsList, "rounds" | "advisors">;
  /** The handle of Meta, which asked. */
  driver?: string;
}

/**
 * CVP-FR-HRGH: collapsed when it first renders, with the number of advisors in
 * its control. A native button, so the keyboard and the pointer both toggle it.
 */
export function AdvisorsListView({ attachment, driver }: AdvisorsListViewProps) {
  const [expanded, setExpanded] = useState(false);
  const listId = useId();
  const rounds = roundsOf(attachment);
  if (rounds.length === 0) return null;
  const count = advisorCount(rounds);
  return (
    <div className="advisors" data-testid="advisors-list">
      <button
        type="button"
        className="tool-disclosure"
        data-testid="advisors-toggle"
        aria-expanded={expanded}
        aria-controls={listId}
        onClick={() => setExpanded((open) => !open)}
      >
        <Icon.CaretRight
          size={11}
          className="icon tool-disclosure__chevron"
          aria-hidden="true"
        />
        <span>Advisors ({count})</span>
      </button>
      {expanded && (
        <ol id={listId} className="advisors__list">
          {rounds.map((round, i) => (
            <RoundSection key={i} round={round} driver={driver} />
          ))}
        </ol>
      )}
    </div>
  );
}
