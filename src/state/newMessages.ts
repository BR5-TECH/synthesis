/**
 * The new messages of the Dashboard conversation (`DSH-dashboard.md` DSH-FR-LKHX to
 * DSH-FR-PXVV, `GPR-gerald-presence.md` GPR-FR-NVWM): the messages of the agent that no
 * window with the focus showed yet.
 */
import { useCallback, useEffect, useState } from "react";

import { listDiscussions } from "../api";
import { onDiscussionChanged, onWorktreeContextChanged } from "../events";
import { logDebug } from "../logging";
import { factoryEventLines, isForAgentAlone, quietEventReason } from "../text/factoryEvent";
import type { Comment, Discussion } from "../types";
import { noteConversationRead, useDashboardView } from "./dashboardView";

/** The first new message, and how many there are. */
export interface NewMessages {
  from: string;
  count: number;
}

/** DSH-FR-LKHX: the messages after `readAt`. The author read what stands before an own message. */
export function newMessages(comments: readonly Comment[], readAt: string | null): NewMessages | null {
  if (readAt === null) return null;
  const at = Date.parse(readAt);
  const answered = comments.map((c) => c.author.kind).lastIndexOf("human");
  const fresh = comments
    .slice(answered + 1)
    .filter((c) => factoryEventLines(c) === null && !isForAgentAlone(c) && Date.parse(c.createdAt) > at);
  return fresh.length > 0 ? { from: fresh[0].id, count: fresh.length } : null;
}

/** DSH-FR-PXVV: whether a comment is an event with nothing to do. */
export const isQuiet = (comment: Comment): boolean => quietEventReason(comment) !== null;

/** Whether the author can see this window now. */
export const isWatched = (): boolean => document.visibilityState !== "hidden" && document.hasFocus();

/**
 * DSH-FR-LKHX: keep the instant of the newest message that a window with the focus
 * showed. A surface of the conversation other than the Dashboard calls it with what it shows.
 */
export function useReadMark(last: Pick<Comment, "createdAt"> | null): void {
  const at = last?.createdAt ?? null;
  useEffect(() => {
    if (at === null) return;
    const mark = () => {
      if (isWatched()) noteConversationRead(at);
    };
    mark();
    window.addEventListener("focus", mark);
    return () => window.removeEventListener("focus", mark);
  }, [at]);
}

const isFloor = ({ target }: Discussion) => target.kind === "factory" && target.surface === "floor";

/** GPR-FR-NVWM: whether the conversation has a new message, wherever the author is. */
export function useHasNewMessage(projectKey: string | undefined): boolean {
  const { conversationReadAt } = useDashboardView(projectKey);
  const [comments, setComments] = useState<readonly Comment[]>([]);
  const read = useCallback(() => {
    listDiscussions({ kind: "factory", surface: "floor", subject: null }).then(
      (list) => setComments((Array.isArray(list) ? list : []).find((d) => !d.resolved)?.comments ?? []),
      (error: unknown) => logDebug(["frontend"], "the new messages could not be read", { error: String(error) }),
    );
  }, []);
  useEffect(() => {
    read();
    const pending = [
      onDiscussionChanged((discussion) => {
        if (isFloor(discussion)) setComments(discussion.comments);
      }),
      onWorktreeContextChanged(read),
    ];
    return () => pending.forEach((p) => void p.then((stop) => stop()).catch(() => {}));
  }, [read, projectKey]);
  return newMessages(comments, conversationReadAt) !== null;
}
