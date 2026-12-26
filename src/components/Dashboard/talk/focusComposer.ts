/** Put the caret in the composer of the Dashboard conversation, in whichever surface shows it. */
import { focusDiscussion, requestPendingFocus } from "../../../state/discussionFocus";

let conversationId: string | null = null;

/** The conversation of the open project. Each surface that opens it says its id. */
export function noteConversation(id: string): void {
  conversationId = id;
}

export const knownConversation = (): string | null => conversationId;

export function focusConversationComposer(): void {
  if (!conversationId) return;
  if (focusDiscussion(conversationId, "composer") === "closed") requestPendingFocus(conversationId, "composer");
}
