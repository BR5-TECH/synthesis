/**
 * DCR-FR-16 / DCR-FR-27: what the review says when a decision is refused.
 *
 * Words rather than a typed token, because the author is the one who has to
 * decide what to do next — and every one of these says what happened to the
 * task, which is the thing they most need to know. Nothing here is a colour or
 * a tone: a refusal is legible without colour discrimination (DCR-FR-28).
 */
import { rateLimitMessage } from "../../rateLimitError";
import { COMMENT_IDENTITY_ERRORS, EDIT_DESTINATION_ERRORS,
  PROMPT_PROPOSAL_ERRORS, PROPOSAL_ERRORS } from "../../types";
import type { TaskChangeProposal } from "../../types";

/** The proposing agent, as the surface names it. */
export function authorHandle(proposal: TaskChangeProposal): string {
  return proposal.agent.kind === "agent"
    ? `@${proposal.agent.handle}`
    : proposal.agent.login;
}

/** DCR-FR-16: a typed refusal in the terms the author can act on. */
export function decisionMessage(error: string): string {
  // DCP-FR-BMLX: the one refusal an author can do something about without
  // leaving the surface — rejecting still clears the change.
  if (error.includes(PROPOSAL_ERRORS.anchorLost)) {
    return "The text this edit alters is no longer in the prompt. Reject it to clear it, or undo your rewrite to bring it back.";
  }
  if (error.includes(PROPOSAL_ERRORS.hunkAlreadyDecided)) {
    return "This edit has already been decided.";
  }
  // DCR-FR-NYDA: a decision made from a stale reading, on a change the agent
  // has since withdrawn.
  if (error.includes(PROPOSAL_ERRORS.hunkWithdrawn)) {
    return "The agent withdrew this edit, so it cannot be decided. Nothing was changed.";
  }
  if (error.includes(PROPOSAL_ERRORS.hunkNotFound)) {
    return "This edit is no longer part of the proposal.";
  }
  if (error.includes(PROPOSAL_ERRORS.alreadyDecided)) {
    return "This edit has already been decided.";
  }
  if (error.includes(PROPOSAL_ERRORS.pathMissing)) {
    return "That file is no longer in the task, so this edit cannot be applied.";
  }
  // DCP-FR-11: the proposal's conversation is resolved, and a decision there
  // would append into it. Reopening it is what lets the decision through.
  if (error.includes(PROPOSAL_ERRORS.discussionResolved)) {
    return "The discussion this proposal was posted in is resolved. Reopen it to decide this edit. Nothing was changed.";
  }
  if (error.includes(PROPOSAL_ERRORS.writeFailed)) {
    return "The prompt file could not be written. Nothing was changed.";
  }
  if (error.includes(PROPOSAL_ERRORS.acceptanceInProgress)) {
    return "Another edit to this task is still being applied. Try again in a moment.";
  }
  if (error.includes(PROPOSAL_ERRORS.historyRecoveryFailed)) {
    return "This task's History could not be reconciled, so nothing about it can be decided until it is.";
  }
  if (error.includes(PROPOSAL_ERRORS.notFound)) {
    return "This proposed edit is no longer available.";
  }
  return error;
}

/**
 * PCR-FR-QHZN / PCR-FR-15: a typed refusal of a decision about a prompt or DOC
 * file, in the words of the task review, with "file" for "task".
 */
export function fileDecisionMessage(error: string): string {
  const E = PROMPT_PROPOSAL_ERRORS;
  if (error.includes(E.notOnBranch)) {
    return "The text that this edit changes is not on that branch. Use Change… to choose another place. Nothing was changed.";
  }
  if (error.includes(EDIT_DESTINATION_ERRORS.missing) || error.includes(EDIT_DESTINATION_ERRORS.unknown)) {
    return "The place of this edit is not there any more. Use Change… to choose another one. Nothing was changed.";
  }
  if (error.includes(E.anchorLost)) {
    return "The text this edit alters is no longer in the file. Reject it to clear it, or undo your rewrite to bring it back.";
  }
  if (error.includes(E.hunkAlreadyDecided) || error.includes(E.alreadyDecided)) {
    return "This edit has already been decided.";
  }
  // PCR-FR-QHZN / DCR-FR-NYDA: the change was withdrawn after it was read.
  if (error.includes(E.hunkWithdrawn)) {
    return "The agent withdrew this edit, so it cannot be decided. Nothing was changed.";
  }
  if (error.includes(E.hunkNotFound)) {
    return "This edit is no longer part of the proposal.";
  }
  if (error.includes(E.artifactNotFound)) {
    return "That file is no longer in the project, so this edit cannot be applied.";
  }
  if (error.includes(E.notAPrompt)) {
    return "That file is no longer a prompt or a document, so this edit cannot be applied.";
  }
  if (error.includes(E.discussionResolved)) {
    return "The discussion this proposal was posted in is resolved. Reopen it to decide this edit. Nothing was changed.";
  }
  if (error.includes(E.writeFailed)) {
    return "The file could not be written. Nothing was changed.";
  }
  if (error.includes(E.acceptanceInProgress)) {
    return "Another edit to this file is still being applied. Try again in a moment.";
  }
  if (error.includes(E.candidateStale)) {
    return "This edit has been rewritten elsewhere since you changed it.";
  }
  if (error.includes(E.notFound)) {
    return "This proposed edit is no longer available.";
  }
  return error;
}

/** PCR-FR-DMKE: a refused undo of the last acceptance, in words. */
export function undoMessage(error: string): string {
  const E = PROMPT_PROPOSAL_ERRORS;
  if (error.includes(E.fileChanged)) {
    return "The file changed after you accepted these edits, so they cannot be taken back. Nothing was changed.";
  }
  if (error.includes(E.nothingToUndo)) return "There are no accepted edits to take back.";
  if (error.includes(E.proposalPending)) {
    return "This file has another open proposal. Decide it first, then take these edits back.";
  }
  return fileDecisionMessage(error);
}

/**
 * DCR-FR-TOOT: a typed refusal of a new-task decision or of a confirmation of
 * the decomposition, in words (the codes of `DCP-task-change-proposals.md`,
 * "New-task proposals"). A code that is not known here gets the `fallback`
 * sentence, so no raw backend text reaches the card.
 */
export function newTaskMessage(error: unknown, fallback: string): string {
  const code = typeof error === "string" ? error : error instanceof Error ? error.message : "";
  const comment = identityBlockText(code);
  if (comment !== null) return comment;
  if (code.includes("already_decided")) return "This proposed task has already been decided.";
  if (code.includes("proposal_not_found")) return "This proposed task is no longer available.";
  if (code.includes("task_not_found")) return "The original task is no longer in the project. Nothing was changed.";
  if (code.includes("decomposition_confirmed")) return "The decomposition of this task is confirmed.";
  if (code.includes("new_task_proposal_pending")) {
    return "A proposed task is still waiting for a decision. Decide it first.";
  }
  if (code.includes("nothing_accepted")) {
    return "No proposed task is accepted, so there is no decomposition to confirm.";
  }
  if (code.includes("task_archived")) return "This task is archived. Restore it to decide its proposals.";
  if (code.includes("task_graduated")) return "This task is implemented, so its proposals can not be decided.";
  if (code.includes("task_locked_by_graduation")) {
    return "An implementation run holds this task. Decide when the run ends.";
  }
  if (code.includes("task_github_shadow")) {
    return "This task mirrors a GitHub issue, so its proposals can not be decided.";
  }
  if (code.includes("discussion_resolved")) {
    return "The discussion this proposal was posted in is resolved. Reopen it to decide. Nothing was changed.";
  }
  if (code.includes("write_failed")) return "The files could not be written. Nothing was changed.";
  return fallback;
}

/** CMS-FR-12: the identity refusals that a decision takes from the comment it appends. */
function identityBlockText(code: string): string | null {
  // GTC-FR-HZXW: a rate limit says when requests can start again.
  const limited = rateLimitMessage(code);
  if (limited) return `${limited} Nothing was changed.`;
  switch (code) {
    case COMMENT_IDENTITY_ERRORS.selectionRequired:
      return "Choose which GitHub token this project uses before deciding.";
    case COMMENT_IDENTITY_ERRORS.githubUnreachable:
      return "Could not reach GitHub, so the decision could not be attributed. Nothing was changed.";
    case COMMENT_IDENTITY_ERRORS.keychainUnavailable:
      return "The system keychain is unavailable, so the decision could not be attributed. Nothing was changed.";
    default:
      return null;
  }
}
