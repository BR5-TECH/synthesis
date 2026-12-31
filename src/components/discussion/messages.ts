/**
 * What a refused comment operation and a failed agent turn say to the author.
 *
 * Kept apart from the rail so the rules stay readable and testable on their own.
 */
import { tlsFailureMessage } from "../../tlsError";
import {
  AGENT_TURN_FAILURES,
  COMMENT_ERRORS,
  type AgentTurn,
  type RemoteConversationReason,
} from "../../types";
import { CONVERSATION_REASON_TEXT } from "../remoteConversationText";
import { isRemoteAgentId } from "../RemoteMark";

/**
 * The part of a refused dispatch that is safe to log: the typed failure code,
 * or `"unexpected"`. Any other text can be an argument error that quotes the
 * value it refused, and an origin can hold a quoted passage, which is user
 * content.
 */
export function loggableTurnFailure(raw: string): string {
  return (Object.values(AGENT_TURN_FAILURES) as string[]).includes(raw)
    ? raw
    : "unexpected";
}

/** CTA-FR-GGWV: the sentence of a `refused_request` failure, on every surface. */
export const REFUSED_REQUEST_SENTENCE = "The agent's provider refused the request.";

/** AGT-FR-CEYS: what a failed turn of a remote agent says. */
export const REMOTE_UNAVAILABLE_SENTENCE = "The remote agent can not answer now.";
export const REMOTE_FAILED_SENTENCE = "The remote agent reported an error.";
export const REMOTE_TOO_LARGE_SENTENCE = "The remote agent sent more data than one turn can receive.";

/**
 * AGT-FR-WPNC: the causes of a remote agent that stand in the place of what a
 * local agent says, or does not say, for the same failure.
 */
const REMOTE_CAUSES: Partial<Record<string, string>> = {
  [AGENT_TURN_FAILURES.unreachable]:
    "There is no connection to the remote agent, or the connection was lost.",
  [AGENT_TURN_FAILURES.timedOut]: "The remote agent did not answer in time.",
  [AGENT_TURN_FAILURES.rejected]: "The remote agent refused the token.",
  [AGENT_TURN_FAILURES.refusedRequest]: "The remote agent refused the request.",
  [AGENT_TURN_FAILURES.invalidResponse]: "The answer of the remote agent can not be read.",
  [AGENT_TURN_FAILURES.emptyReply]: "The remote agent answered with nothing.",
  [AGENT_TURN_FAILURES.keychainUnavailable]:
    "The system keychain is unavailable, so the agent could not be reached.",
};

/**
 * CTA-FR-EXVN: the one detail a failed contribution names — the host and the
 * cause of a refused certificate, for a refused request the sentence and then
 * the provider's own message (CTA-FR-GGWV), or the cause of a remote agent
 * (AGT-FR-WPNC). `null` for every other failure, which names nothing but the
 * Retry beside it.
 */
export function failedTurnDetail(turn: AgentTurn): string | null {
  const remoteCause = isRemoteAgentId(turn.agentId) && REMOTE_CAUSES[turn.failure ?? ""];
  if (remoteCause) return remoteCause;
  if (turn.failure === AGENT_TURN_FAILURES.refusedRequest) {
    const message = turn.providerMessage?.trim();
    return message ? `${REFUSED_REQUEST_SENTENCE} ${message}` : REFUSED_REQUEST_SENTENCE;
  }
  if (turn.failure === AGENT_TURN_FAILURES.remoteUnavailable) {
    const reason = turn.providerMessage as RemoteConversationReason | null | undefined;
    return (reason && CONVERSATION_REASON_TEXT[reason]) || REMOTE_UNAVAILABLE_SENTENCE;
  }
  // The message is data of the remote agent: it shows as plain text.
  if (turn.failure === AGENT_TURN_FAILURES.remoteFailed) {
    const message = turn.providerMessage?.trim();
    return message ? `${REMOTE_FAILED_SENTENCE} ${message}` : REMOTE_FAILED_SENTENCE;
  }
  if (turn.failure === AGENT_TURN_FAILURES.remoteTooLarge) {
    return REMOTE_TOO_LARGE_SENTENCE;
  }
  if (turn.failure !== AGENT_TURN_FAILURES.tlsUntrusted || !turn.tlsFailure) {
    return null;
  }
  return tlsFailureMessage(turn.tlsFailure);
}

/**
 * CTA-FR-IGNT: what a failed turn says at the foot of its card.
 *
 * The typed failures are matched on rather than printed, for the same reason
 * CMT-FR-34's are: each names a different thing for the author to do next — fix
 * a provider, reopen a discussion, or simply ask again.
 */
export function turnFailureMessage(raw: string): string {
  switch (raw) {
    case AGENT_TURN_FAILURES.agentNotFound:
      return "That agent is not enrolled in this project.";
    case AGENT_TURN_FAILURES.agentUnavailable:
      return "That agent's provider or model is no longer available. Check the agent in the Settings window.";
    case AGENT_TURN_FAILURES.discussionResolved:
      return "This discussion was resolved, so the agent could not answer.";
    case AGENT_TURN_FAILURES.contextUnavailable:
      return "The material under discussion could not be read, so the agent was not asked.";
    case AGENT_TURN_FAILURES.unreachable:
      return "The agent's provider could not be reached.";
    case AGENT_TURN_FAILURES.rejected:
      return "The agent's provider refused the credentials. Re-verify it in Settings → AI providers → AI API.";
    case AGENT_TURN_FAILURES.timedOut:
      return "The agent did not answer in time.";
    case AGENT_TURN_FAILURES.emptyReply:
      return "The agent answered with nothing.";
    case AGENT_TURN_FAILURES.keychainUnavailable:
      return "The system keychain is unavailable, so the agent could not be reached.";
    case AGENT_TURN_FAILURES.tlsUntrusted:
      return "The certificate of the agent's provider is not trusted.";
    case AGENT_TURN_FAILURES.invalidResponse:
      return "The agent's provider answered with a reply the app could not read.";
    case AGENT_TURN_FAILURES.invalidRequest:
      return "The app could not make a request for the agent's provider.";
    case AGENT_TURN_FAILURES.refusedRequest:
      return REFUSED_REQUEST_SENTENCE;
    case AGENT_TURN_FAILURES.remoteUnavailable:
      return REMOTE_UNAVAILABLE_SENTENCE;
    case AGENT_TURN_FAILURES.remoteFailed:
      return REMOTE_FAILED_SENTENCE;
    case AGENT_TURN_FAILURES.remoteTooLarge:
      return REMOTE_TOO_LARGE_SENTENCE;
    case AGENT_TURN_FAILURES.outputLimit:
      // CTA-FR-OBRZ.
      return "The agent used its whole output limit before it answered.";
    case AGENT_TURN_FAILURES.toolsUnavailable:
      // CTA-FR-MDTJ.
      return "The tools of Synthesis are not available. Try again.";
    default:
      return raw;
  }
}

/**
 * CMT-FR-LMMQ / CMT-FR-QZXV: the sentence of an attachment refusal, or `null`
 * for any other refusal.
 *
 * A refusal of the form `<code>: <filename>` names the file. A bare code reads
 * without a name.
 */
export function attachmentRefusalMessage(raw: string): string | null {
  const split = raw.indexOf(": ");
  const code = split === -1 ? raw : raw.slice(0, split);
  const filename = split === -1 ? null : raw.slice(split + 2);
  const named = (sentence: string) => (filename === null ? sentence : `${filename}: ${sentence}`);
  const file = filename ?? "This file";
  switch (code) {
    case COMMENT_ERRORS.noTextExtracted:
      return `${file} has no text to read. Scanned documents are not supported.`;
    case COMMENT_ERRORS.documentUnreadable:
      return `${file} could not be read. It can be damaged or encrypted.`;
    case COMMENT_ERRORS.extractedTextTooLarge:
      return filename === null
        ? "The text of this file is above the Extracted text limit."
        : `The text of ${filename} is above the Extracted text limit.`;
    case COMMENT_ERRORS.unsupportedMediaType:
      return named("This file type cannot be attached.");
    case COMMENT_ERRORS.attachmentTooLarge:
      return named("This file is above the attachment size limit.");
    case COMMENT_ERRORS.malformedAttachment:
      return named("This attachment could not be read.");
    default:
      return null;
  }
}

/**
 * CMT-FR-34: what a refused operation says to the author.
 *
 * The wire strings are matched on rather than printed: `discussion_resolved` is a fact
 * about what someone else did and is recoverable by reloading, while
 * `invalid_fragment` is not something the author can act on at all. Rendering the
 * slug would leak an implementation detail and tell them neither.
 */
export function commentErrorMessage(raw: string): string {
  const attachment = attachmentRefusalMessage(raw);
  if (attachment !== null) return attachment;
  switch (raw) {
    case COMMENT_ERRORS.discussionResolved:
      return "This discussion was resolved, so it takes no new comments.";
    case COMMENT_ERRORS.discussionIsPermanent:
      return "The Dashboard conversation stays open, so it cannot be resolved.";
    case COMMENT_ERRORS.discussionNotFound:
      return "This thread is no longer in the artifact's comments.";
    case COMMENT_ERRORS.quotedCommentNotInDiscussion:
      return "A quoted message is not part of this thread.";
    case COMMENT_ERRORS.invalidFragment:
      return "That selection could not be anchored. Select the passage again.";
    case COMMENT_ERRORS.artifactNotFound:
      return "This file is no longer in the project, so it cannot be discussed.";
    case COMMENT_ERRORS.taskNotFound:
      return "This task is no longer in the project.";
    case COMMENT_ERRORS.noteNotFound:
      return "This note is no longer in the project, so it cannot be discussed.";
    case COMMENT_ERRORS.unknownStream:
      return "This work stream is no longer in the project, so its change cannot be discussed.";
    case COMMENT_ERRORS.changeNotFound:
      return "This OpenSpec change is no longer in its work stream, so it cannot be discussed.";
    case COMMENT_ERRORS.documentNotFound:
      return "This document is no longer in the Documents collection, so it cannot be discussed.";
    case COMMENT_ERRORS.emptyBody:
      return "Write an opening message to start this conversation.";
    case COMMENT_ERRORS.notSupported:
      return "This conversation cannot be started that way.";
    case COMMENT_ERRORS.storeUnavailable:
      return "Conversations for this repository could not be reached, so nothing was read or written.";
    default:
      return raw;
  }
}
