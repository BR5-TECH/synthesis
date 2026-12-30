/**
 * The decisions on the edits of a file from a card
 * (`DCC-decision-cards.md` DCC-FR-UFFJ, `PCR-prompt-change-review.md`
 * PCR-FR-AXPW, PCR-FR-14). The document that is open in the side, or in a tab,
 * follows through the proposal store. An unsaved text of the author reaches
 * the disk before the edits are accepted, as in the Editor tab.
 */
import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import type { EditSessionStore } from "../../../state/editSessions";
import { acceptAtDestination, isElsewhere } from "../../../state/editDestinations";
import { runMainBranchWrite, WRITE_CANCELLED } from "../../../state/mainBranchWrite";
import { notePromptProposalChanged } from "../../../state/promptProposals";
import { PROMPT_PROPOSAL_ERRORS, type ProjectAgent, type PromptChangeProposal, type PromptDecisionOutcome } from "../../../types";
import type { DecisionContext } from "../../../types/conversation";
import { CANCELLED } from "./useDecision";
import { dispatchDecision } from "../../TaskDiscussion/decisionDispatch";

function settle(
  proposal: PromptChangeProposal,
  outcome: PromptDecisionOutcome,
  agents: readonly ProjectAgent[],
  how: "accepted" | "declined" | "undone",
  tell: (send: () => void) => void = (send) => send(),
): void {
  notePromptProposalChanged({ artifactId: proposal.artifactId, proposal: outcome.proposal });
  logInfo(["frontend"], "edits of a file decided on a card", { proposalId: proposal.id, how, resolved: outcome.resolved });
  if (how === "undone" || !outcome.resolved) return;
  tell(() => {
    void dispatchDecision(proposal, outcome, undefined, agents, "").catch((error: unknown) => {
      logWarn(["ai", "frontend"], "could not tell the agent what was decided", { proposalId: proposal.id, error: String(error) });
    });
  });
}

/** Bring the session of the file to what the disk now holds. A session with unsaved text keeps it. */
async function followFile(sessions: EditSessionStore, artifactId: string): Promise<void> {
  const session = sessions.get(artifactId);
  if (!session || session.dirty) return;
  await sessions.resetRestored(artifactId).catch((error: unknown) => {
    logWarn(["frontend"], "the file could not be read again after a decision", { error: String(error) });
  });
}

async function flush(sessions: EditSessionStore, artifactId: string): Promise<void> {
  const session = sessions.get(artifactId);
  if (!session?.dirty || session.conflict) return;
  const flushed = await sessions.flush(artifactId);
  if (!flushed.ok) throw new Error(PROMPT_PROPOSAL_ERRORS.writeFailed);
}

const fileNameOf = (proposal: PromptChangeProposal) => proposal.path.split("/").pop() ?? proposal.path;

export interface EditDecisionInput {
  proposal: PromptChangeProposal;
  sessions: EditSessionStore;
  agents: readonly ProjectAgent[];
  at: DecisionContext;
  /** DCC-FR-XVCS: takes the start of the turn that answers, to send it later. */
  tell?: (send: () => void) => void;
}

export async function acceptEdits(
  { proposal, sessions, agents, at, tell }: EditDecisionInput,
  hunkIds: string[],
): Promise<PromptDecisionOutcome | typeof CANCELLED> {
  const edits = { proposalId: proposal.id, fileName: fileNameOf(proposal), count: hunkIds.length };
  const outcome = await acceptAtDestination(edits, async (destination) => {
    // PCR-FR-ZSVJ: a write at another place leaves the file of this worktree alone.
    if (!isElsewhere(destination)) await flush(sessions, proposal.artifactId);
    return api.acceptPromptChangeHunks(proposal.id, hunkIds, null, at, destination);
  });
  if (outcome === WRITE_CANCELLED) return CANCELLED;
  settle(proposal, outcome, agents, "accepted", tell);
  if (!outcome.proposal.elsewhere) await followFile(sessions, proposal.artifactId);
  return outcome;
}

export async function rejectEdits({ proposal, agents, at, tell }: EditDecisionInput): Promise<PromptDecisionOutcome> {
  const outcome = await api.declinePromptChangeProposal(proposal.id, null, at);
  settle(proposal, outcome, agents, "declined", tell);
  return outcome;
}

/** DCC-FR-BVEL: take the last acceptance back. */
export async function undoEdits({ proposal, sessions, agents, at }: EditDecisionInput): Promise<PromptDecisionOutcome | typeof CANCELLED> {
  const elsewhere = Boolean(proposal.elsewhere);
  if (!elsewhere) await flush(sessions, proposal.artifactId);
  const undo = () => api.undoPromptChangeAcceptance(proposal.id, at);
  // The backend refuses where the place is on a main branch with no confirmation.
  const outcome = await runMainBranchWrite("accept_change", undo, { ensured: elsewhere });
  if (outcome === WRITE_CANCELLED) return CANCELLED;
  settle(proposal, outcome, agents, "undone");
  if (!elsewhere) await followFile(sessions, proposal.artifactId);
  return outcome;
}

/** The refusals of an undo and of a decision, in words. */
export function editRefusal(reason: unknown): string {
  const text = String(reason instanceof Error ? reason.message : reason);
  if (text.includes("file_changed")) return "The file changed after that, so the edits cannot be taken back.";
  if (text.includes("nothing_to_undo")) return "There is nothing to take back.";
  if (text.includes("anchor_lost")) return "The text that this edit changes is not there. Choose another place with Change…, or look at the edit in the document.";
  if (text.includes("destination_missing") || text.includes("unknown_destination")) return "The place of this edit is not there any more. Choose another one with Change….";
  if (text.includes("proposal_pending")) return "Other edits of this file wait. Decide them first.";
  return text;
}
