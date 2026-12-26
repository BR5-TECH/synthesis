/**
 * What the conversation tab needs to continue a discussion
 * (`CVP-conversation-presentation.md` CVP-FR-33, CVP-FR-36).
 *
 * The tab renders a discussion with no owner layout behind it, so it needs the
 * discussion itself and the two operations a card invokes: reply and
 * Resolve. Every one is the operation every owner invokes, and each one
 * dispatches turns by the conversation's own rules, so the agents a message
 * reaches do not depend on where it was typed.
 *
 * What the surface shows besides the discussion — the pending placeholders, the
 * failed contribution, the unread state — is read by the shared surface itself
 * from the session stores (`./useDiscussionRuntime.ts`), so this hook holds none
 * of it.
 *
 * The discussion comes from `../state/conversationThreads`, which keeps
 * `"read comment thread"` to a conversation no surface has listed.
 */
import { claimSpeechPost, spokenOriginalArgs } from "../state/speechPosts";
import { useCallback, useMemo, useRef } from "react";

import {
  addComment as addCommentApi,
  setDiscussionResolution,
} from "../api";
import { addressesEveryone, agentRoster } from "../components/agentTags";
import { logDebug, logWarn } from "../logging";
import { loggableTurnFailure } from "../components/discussion/messages";
import {
  dispatchTargets,
  reachesByDefault,
  withoutAwaitingReply,
} from "../state/activeAgents";
import { useProjectAgents } from "../state/agentRegistry";
import {
  publishThread,
  useConversationThread,
} from "../state/conversationThreads";
import { dispatchComment } from "../state/agentGroupSwitch";
import { commentOnlyArgs, isCommentOnly } from "../state/commentOnly";
import { locatorOf, originFor } from "../state/discussionOrigin";
import {
  getDiscussionSession,
  setDiscussionError,
  setDiscussionTurnFailure,
  setDiscussionTurns,
  upsertDiscussionTurn,
} from "../state/discussionSession";
import { useSharedCommentIdentity } from "./useSharedCommentIdentity";
import type {
  AttachmentInput,
  CommentQuote,
  Discussion,
  DiscussionTarget,
  Participant,
  ProjectAgent,
} from "../types";

function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

export { originFor };

/**
 * CTA-FR-QUXJ / CTA-FR-DGOC: dispatch a turn to each agent a message addresses.
 *
 * For a reply the active set is read from the discussion's own comments. For a
 * discussion that has just been opened, the message has no earlier comment, so
 * it reaches the agents it names and nobody where it names none. The same rule
 * serves both. Never logs the body: it is user content.
 */
export function dispatchTurnsFor(
  discussion: Discussion,
  body: string,
  agents: readonly ProjectAgent[],
): void {
  const roster = agentRoster([...agents]);
  // CTA-FR-SZOC: the agents that a speech reached get the comment through
  // "end speech turn", so it is not dispatched to them again.
  const spoken = claimSpeechPost(discussion, body);
  if (isCommentOnly(body)) return;
  const targets = dispatchTargets(discussion, body, roster).filter(
    (nickname) => !spoken.has(nickname),
  );
  if (targets.length === 0) {
    logDebug(["ai", "frontend"], "a comment reached no agent", {
      threadId: discussion.id,
      enrolled: roster.nicknames.length,
    });
    return;
  }
  const triggerCommentId =
    discussion.comments[discussion.comments.length - 1]?.id;
  if (!triggerCommentId) return;
  const origin = originFor(discussion);
  if (addressesEveryone(body, roster)) {
    // AGT-FR-35: what a reader asking "why three answers?" needs.
    logDebug(["ai", "frontend"], "a comment addressed every agent that can answer", {
      threadId: discussion.id,
      agents: targets.join(" "),
      count: targets.length,
    });
  }
  // CTA-FR-JQDM / AGC-FR-29: dispatching ends the wait, so the surface that
  // caused it forgets it.
  setDiscussionTurns(
    discussion.id,
    withoutAwaitingReply(
      getDiscussionSession(discussion.id).turns,
      targets,
      discussion.id,
    ),
  );
  // CTA-FR-UUXA: a new message retires the refusal the last one met, once for
  // the whole batch, so one agent's acceptance does not hide another's refusal.
  setDiscussionTurnFailure(discussion.id, undefined);
  dispatchComment(
    {
      nicknames: targets,
      origin,
      triggerCommentId,
      byDefault: reachesByDefault(discussion, body, roster),
    },
    {
      // Upsert: the backend publishes the registration event before the call
      // resolves, with no ordering between the two.
      onTurn: (turn) => upsertDiscussionTurn(discussion.id, turn),
      onError: (e, nickname) => {
        // CTA-FR-UUXA: the refusal renders at the foot of the discussion. The
        // log carries the typed code only (see `loggableTurnFailure`).
        setDiscussionTurnFailure(discussion.id, errorText(e));
        logWarn(["ai", "frontend"], "an agent turn could not be dispatched", {
          threadId: discussion.id,
          nickname: nickname ?? targets.join(" "),
          failure: loggableTurnFailure(errorText(e)),
        });
      },
    },
  );
}

/**
 * CTA-FR-QUXJ: post a reply into a discussion and dispatch its turns, by the
 * same rules wherever it was typed. The conversation tab posts through it, and
 * so does the retained voice handle of an opening composer after its first
 * post created the discussion (`VOM-voice-mode.md` VOM-FR-NERG, VOM-FR-BCRD).
 * A refusal records the typed error inline and rejects.
 */
export async function postReply(
  locator: ReturnType<typeof locatorOf>,
  discussionId: string,
  body: string,
  quotes: CommentQuote[],
  attachments: AttachmentInput[],
  agents: readonly ProjectAgent[],
): Promise<Discussion> {
  try {
    const updated = await addCommentApi({
      ...locator,
      discussionId,
      body,
      quotes,
      attachments,
      // VOM-FR-QWMK: the transcript of a translated speech comment.
      ...spokenOriginalArgs(body),
      ...commentOnlyArgs(body),
    });
    setDiscussionError(discussionId, undefined);
    publishThread(updated);
    dispatchTurnsFor(updated, body, agents);
    return updated;
  } catch (e) {
    // CMT-FR-34 / CMT-FR-51: the typed error renders inline and the body and
    // every pending attachment stay, so the message is corrected and sent
    // without being retyped. The rejection tells the composer not to clear.
    setDiscussionError(discussionId, errorText(e));
    throw e;
  }
}

export interface ConversationSession {
  thread: Discussion | undefined;
  identity: Participant | null;
  identityError: string | null;
  agents: readonly ProjectAgent[];
  reply: (
    discussionId: string,
    body: string,
    quotes: CommentQuote[],
    attachments: AttachmentInput[],
  ) => Promise<void>;
  setResolved: (discussionId: string, resolved: boolean) => Promise<void>;
}

export function useConversationSession(
  threadId: string | null,
  target: DiscussionTarget | undefined,
): ConversationSession {
  const thread = useConversationThread(threadId);
  const agents = useProjectAgents();
  // The identity is project-wide and shared, so it is never read again here.
  const { identity, identityError } = useSharedCommentIdentity();

  const agentsRef = useRef<readonly ProjectAgent[]>(agents);
  agentsRef.current = agents;
  const locator = useMemo(() => (target ? locatorOf(target) : {}), [target]);

  const reply = useCallback(
    async (
      discussionId: string,
      body: string,
      quotes: CommentQuote[],
      attachments: AttachmentInput[],
    ) => {
      await postReply(locator, discussionId, body, quotes, attachments, agentsRef.current);
    },
    [locator],
  );

  const setResolved = useCallback(
    async (discussionId: string, resolved: boolean) => {
      try {
        const updated = await setDiscussionResolution({
          ...locator,
          discussionId,
          resolved,
        });
        setDiscussionError(discussionId, undefined);
        publishThread(updated);
      } catch (e) {
        setDiscussionError(discussionId, errorText(e));
      }
    },
    [locator],
  );

  return { thread, identity, identityError, agents, reply, setResolved };
}
