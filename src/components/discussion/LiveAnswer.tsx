/**
 * The answer that a model writes now (`CTA-comment-agent-turns.md` CTA-FR-YSNS,
 * CTA-FR-GNJU), above the activity status of its turn.
 */
import { activityStatus } from "../../state/agentActivity";
import { useLiveActivity, useLiveReasoning, useLiveText } from "../../state/liveText";
import { visibleBody } from "../../text/spokenPart";
import type { AgentTurn, Comment } from "../../types";
import type { AgentRoster } from "../agentTags";
import { CommentMarkdown } from "../CommentMarkdown";

/** The text of the turn, or nothing once the comment that it became shows. */
export function useAnswerText(turn: AgentTurn, last: Comment | undefined): string {
  const text = useLiveText(turn.id);
  const stored = last?.author.kind === "agent" && last.author.agentId === turn.agentId ? visibleBody(last.body).trim() : null;
  return text.trim() === stored ? "" : text;
}

/** CTA-FR-YSNS: while the text comes, the agent writes. Before and after, its tools say what it does. */
export const answerStatus = (turn: AgentTurn, text: string): string => (text === "" ? activityStatus(turn) : "Writing…");

export function LiveAnswer({ text, roster, className }: { text: string; roster: AgentRoster; className?: string }) {
  if (text === "") return null;
  // A screen reader reads the stored comment. This text changes many times each second.
  return (
    <div className="live-answer" aria-hidden="true" data-testid="live-answer">
      <CommentMarkdown body={text} agentRoster={roster} className={className} />
    </div>
  );
}

/**
 * AGT-FR-CEYS, LVT-FR-CYTT: the reasoning and the latest activity of a remote
 * agent. Both are data of that agent, so they show as plain text.
 */
export function LivePreview({ turnId }: { turnId: string }) {
  const reasoning = useLiveReasoning(turnId);
  const activity = useLiveActivity(turnId);
  if (!reasoning && !activity) return null;
  return (
    <div className="live-preview" data-testid="live-preview">
      {reasoning && (
        // A screen reader does not read it: the text changes many times each second.
        <div className="live-preview__reasoning" aria-hidden="true" data-testid="live-reasoning">
          <p>{reasoning}</p>
        </div>
      )}
      {activity && (
        <p className="live-preview__activity" data-testid="live-activity">
          {activity}
        </p>
      )}
    </div>
  );
}
