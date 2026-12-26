/**
 * FFL-FR-LJHT: the comment of the application that starts an event turn of the
 * Maintainer (`MNT-maintainer.md` MNT-FR-RXLH).
 */
import type { Comment } from "../types";

/** The agent id that the application writes with (CMS-FR-MKEV). */
const SYNTHESIS_AGENT_ID = "synthesis";
/** The start of the comment. The backend holds the same words in `EVENT_LEAD`. */
const EVENT_LEAD = "An event of the Factory started this turn.";

/** The start of the first line of a Factory discussion. The backend holds the same words in `OPENING_LEAD`. */
const OPENING_LEAD = "This is the discussion of";

/** DSH-FR-CCGI: the line that opens the conversation, which says nothing to the author. */
export const isOpeningLine = ({ author, body }: Comment): boolean =>
  author.kind === "agent" && author.agentId === SYNTHESIS_AGENT_ID && body.startsWith(OPENING_LEAD);

/** The facts of the event, one for each line, or null where the comment is no event. */
export function factoryEventLines(comment: Comment): string[] | null {
  const { author, body } = comment;
  if (author.kind !== "agent" || author.agentId !== SYNTHESIS_AGENT_ID || !body.startsWith(EVENT_LEAD)) return null;
  const lines = body.split("\n").filter((line) => line.startsWith("- "));
  return lines.map((line) => line.slice(2));
}
