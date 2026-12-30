/**
 * FFL-FR-LJHT: the comment of the application that starts an event turn of the
 * Maintainer (`MNT-maintainer.md` MNT-FR-RXLH).
 */
import type { Comment } from "../types";

/** The agent id that the application writes with (CMS-FR-MKEV). */
const SYNTHESIS_AGENT_ID = "synthesis";
/** The start of the comment. The backend holds the same words in `EVENT_LEAD`. */
const EVENT_LEAD = "An event of the Factory started this turn.";

/** The start of the line of an event with nothing to do. The backend holds the same words in `QUIET_LEAD`. */
const QUIET_LEAD = "Nothing to do: ";

/** The start of the first line of a Factory discussion. The backend holds the same words in `OPENING_LEAD`. */
const OPENING_LEAD = "This is the discussion of";

/** The start of the line that asks the agent to answer a decision on its card. The backend holds the same words in `DECIDED_LEAD`. */
const DECIDED_LEAD = "The author decided on a card of this conversation.";

/** The start of the line that tells the agent the end of a drift check. The backend holds the same words in `DRIFT_LEAD`. */
const DRIFT_LEAD = "A drift check that you started ended.";

/** The start of the follow-up of a plan proposal. The backend holds the same words in `FOLLOW_UP_LEAD`. */
const FOLLOW_UP_LEAD = "The author decided every row of the proposal.";

/** The two ends of the re-prepare request of a plan proposal. The backend holds the same words in `REPREPARE_ENDS`. */
const REPREPARE_ENDS = ["and propose the change again.", "and propose the changes again."];

/**
 * CMT-FR-QEVB, DSH-FR-CCGI, DCC-FR-BFIX, DRF-FR-HAVS: a line that the application writes for the
 * agent alone: the one that opens the conversation, the one of a decided card, which
 * the card shows itself, the one of a drift check that ended, and the two requests of a
 * plan proposal.
 */
export const isForAgentAlone = ({ author, body }: Comment): boolean =>
  author.kind === "agent" &&
  author.agentId === SYNTHESIS_AGENT_ID &&
  ([OPENING_LEAD, DECIDED_LEAD, DRIFT_LEAD, FOLLOW_UP_LEAD].some((lead) => body.startsWith(lead)) ||
    REPREPARE_ENDS.some((end) => body.endsWith(end)));

/** CMT-FR-QEVB: the comments that the author sees. The same list where none is hidden. */
export function shownComments(comments: Comment[]): Comment[] {
  return comments.some(isForAgentAlone) ? comments.filter((c) => !isForAgentAlone(c)) : comments;
}

/**
 * FFL-FR-DWCR: why an event needed no turn of the agent, or null where it started one or
 * the comment is no event.
 */
export function quietEventReason(comment: Comment): string | null {
  if (factoryEventLines(comment) === null) return null;
  const line = comment.body.split("\n").find((text) => text.startsWith(QUIET_LEAD));
  return line ? line.slice(QUIET_LEAD.length) : null;
}

/** The facts of the event, one for each line, or null where the comment is no event. */
export function factoryEventLines(comment: Comment): string[] | null {
  const { author, body } = comment;
  if (author.kind !== "agent" || author.agentId !== SYNTHESIS_AGENT_ID || !body.startsWith(EVENT_LEAD)) return null;
  const lines = body.split("\n").filter((line) => line.startsWith("- "));
  return lines.map((line) => line.slice(2));
}
