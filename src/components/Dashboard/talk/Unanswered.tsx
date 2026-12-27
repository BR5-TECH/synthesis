/**
 * DSH-FR-BSZP: a message of the author that lost its answer. The end of the application
 * takes the running turn with it, and nothing else tells the author.
 */
import { useEffect, useRef, useState } from "react";

import { dispatchAgentTurn } from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { originFor } from "../../../state/discussionOrigin";
import { upsertDiscussionTurn, useDiscussionSessionPart } from "../../../state/discussionSession";
import { useQuestionSet } from "../../../state/questionSets";
import type { Discussion } from "../../../types";

export function Unanswered({ thread, agent, whole }: { thread: Discussion; agent: string; /** The newest comments are held. */ whole: boolean }) {
  const { turns, turnsLoaded, failedResponse } = useDiscussionSessionPart(thread.id, "turns", "turnsLoaded", "failedResponse");
  const asks = useQuestionSet(thread.id) !== null;
  const last = thread.comments[thread.comments.length - 1];
  /** The last message when the page opened. A message that came later has its turn. */
  const found = useRef<string | null>(null);
  const [, show] = useState(0);
  const [state, setState] = useState<"rest" | "asking" | "refused">("rest");
  useEffect(() => {
    if (!turnsLoaded || found.current !== null) return;
    found.current = last?.id ?? "";
    show((n) => n + 1);
  }, [turnsLoaded, last]);
  if (!whole || !last || last.author.kind !== "human" || last.id !== found.current) return null;
  // A lost connection empties the turns until they are read again.
  if (!turnsLoaded || turns.length > 0 || failedResponse || asks || state === "asking") return null;
  const ask = () => {
    setState("asking");
    dispatchAgentTurn({ nickname: agent, origin: originFor(thread), triggerCommentId: last.id }).then(
      (turn) => {
        logInfo(["frontend"], "a message was asked again", { discussionId: thread.id });
        upsertDiscussionTurn(thread.id, turn);
      },
      (error: unknown) => {
        logWarn(["frontend"], "a message could not be asked again", { discussionId: thread.id, error: String(error) });
        setState("refused");
      },
    );
  };
  return (
    <p className="dash-event" role="status" data-testid="unanswered">
      {state === "refused" ? `${agent} cannot answer now.` : `${agent} did not answer this.`}{" "}
      <button type="button" className="dash-link" onClick={ask}>
        Ask again
      </button>
    </p>
  );
}
