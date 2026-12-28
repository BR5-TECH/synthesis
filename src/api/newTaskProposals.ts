/**
 * The decomposition commands (`DCP-task-change-proposals.md`, "New-task
 * proposals"). This module is the only place their command names live.
 */

import { invoke } from "./invoke";

import type { TaskRecord, NewTaskDecisionOutcome, NewTaskProposal } from "../types";

/** DCP-FR-ZDSP / DCR-FR-RDLK: every new-task proposal, newest first. */
export const listNewTaskProposals = (taskId: string) =>
  invoke<NewTaskProposal[]>("list_new_task_proposals", { taskId });

/** DCR-FR-HWLA: the proposed body, for the task preview tab. */
export const loadNewTaskProposalBody = (proposalId: string) =>
  invoke<{ body: string }>("load_new_task_proposal_body", { proposalId });

/** DCR-FR-UTKG / DCP-FR-KOOA: accept one proposal and create its task. */
export const acceptNewTaskProposal = (proposalId: string, feedback?: string | null) =>
  invoke<NewTaskDecisionOutcome>("accept_new_task_proposal", {
    proposalId,
    feedback: feedback ?? null,
  });

/** DCR-FR-FMRQ / DCP-FR-FZEP: reject one proposal; nothing is created. */
export const rejectNewTaskProposal = (proposalId: string, feedback?: string | null) =>
  invoke<NewTaskDecisionOutcome>("reject_new_task_proposal", {
    proposalId,
    feedback: feedback ?? null,
  });

/** DCR-FR-BELO / DCP-FR-VLLP: the author ends the decomposition. */
export const confirmTaskDecomposition = (taskId: string) =>
  invoke<TaskRecord>("confirm_task_decomposition", { taskId });
