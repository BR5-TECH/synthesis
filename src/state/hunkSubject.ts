/**
 * An edit of a proposal, or one step of its diagram, as the **subject** of the
 * next message of a conversation (`PCR-prompt-change-review.md` PCR-FR-LKWR,
 * `DCR-draft-change-review.md` DCR-FR-JGBZ, `DSD-dashboard-side.md` DSD-FR-OWCO).
 *
 * The subject is a pending attachment of the composer, so it shows as a chip
 * that the author can remove, it stays with the unsent text, and the posted
 * comment carries it as a `proposal_hunk` (CMS-FR-HCKM).
 */
import { STEP_LABEL_LIMIT, type DiagramStep } from "../diagram/diagramSteps";
import type { ProposalHunkReference } from "../types";
import { getDiscussionSession, setComposerAttachments } from "./discussionSession";

/** What a review gives its host when the author discusses an edit. */
export interface DiscussedEdit {
  proposalId: string;
  hunkId: string;
  /** The project-relative path of the file. */
  path: string;
  /** PCP-FR-XDXJ: what changes, in the words of the agent, or null. */
  title: string | null;
  /** The place of the edit in the review, for `Edit 3 of 4`. */
  position: number;
  total: number;
}

/** DCR-FR-JGBZ: what a review gives its host when the author asks about a step. */
export interface AskedDiagramStep {
  proposalId: string;
  hunkId: string;
  path: string;
  /** The title of the diagram, else that of the edit, else `Edit 3`. */
  diagramName: string;
  step: DiagramStep;
}

/** The step alone, for a surface that knows its edit. */
export type AskedStep = Pick<AskedDiagramStep, "diagramName" | "step">;

/** CMS-FR-HCKM: a step as a comment can carry it. */
export function storedStep({ id, label }: DiagramStep): DiagramStep {
  return { id, label: [...label].slice(0, STEP_LABEL_LIMIT).join("") };
}

/** The words of the chip of an edit. */
export function hunkSubjectName({ title, position }: Pick<DiscussedEdit, "title" | "position">): string {
  const place = position > 0 ? `Edit ${position}` : "Edit";
  return title ? `${place}: ${title}` : place;
}

/** The words of the chip of a step: the diagram, then the step. */
export function stepSubjectName({ diagramName, step }: Pick<AskedDiagramStep, "diagramName" | "step">): string {
  return `${diagramName}: ${step.label}`;
}

/**
 * Put the subject in the composer that `sessionKey` names. A message has one
 * subject of this kind, so a new one takes the place of the one before it. The
 * text and the other attachments stay.
 */
export function putHunkSubject(sessionKey: string, reference: ProposalHunkReference, name: string): void {
  const others = getDiscussionSession(sessionKey).attachments.filter((a) => a.input.kind !== "proposalHunk");
  setComposerAttachments(sessionKey, [...others, { input: reference, name }]);
}
