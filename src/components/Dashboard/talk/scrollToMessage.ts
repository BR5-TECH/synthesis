/** Bring one message of the conversation to the middle of the view (`DSH-dashboard.md` DSH-FR-IIZX). */
import { setDiscussionScroll } from "../../../state/discussionSession";

const FOOT = 40;

/**
 * The message and whether the list is at its foot now, or null where the message
 * is not on the page. The place goes into the session of the discussion at once:
 * a list that still counts as being at its foot goes back there when its content
 * grows, and the scroll event comes later than that.
 */
export function scrollToMessage(
  page: HTMLElement | null,
  discussionId: string,
  commentId: string,
): { message: HTMLElement; foot: boolean } | null {
  const message = page?.querySelector<HTMLElement>(`[data-comment-id="${CSS.escape(commentId)}"]`);
  if (!message) return null;
  message.scrollIntoView?.({ block: "center" });
  const list = page?.querySelector<HTMLElement>(".comment-card__messages");
  const foot = list ? list.scrollHeight - list.scrollTop - list.clientHeight < FOOT : false;
  if (list) setDiscussionScroll(discussionId, list.scrollTop, foot);
  return { message, foot };
}

/** DSH-FR-JNMK: show the question set that waits, with the focus on its first answer. */
export function showQuestions(page: HTMLElement | null): void {
  const block = page?.querySelector<HTMLElement>(".discussion-questions");
  block?.scrollIntoView?.({ block: "nearest" });
  block?.querySelector<HTMLElement>("input, textarea, [role=radio]")?.focus();
}
