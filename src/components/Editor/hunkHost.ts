/**
 * What a host of an Editor takes over from the Editor's own discussion column
 * (`PCR-prompt-change-review.md` PCR-FR-LKWR; `DSD-dashboard-side.md`
 * DSD-FR-OWCO, DSD-FR-NELW; `DDS-draft-discussion.md` DDS-FR-BYRP).
 *
 * The review stays in the document. A question about an edit, about a step of a
 * diagram, or about a passage goes out to the host, which puts it in the
 * composer of the conversation that it shows.
 */
import { useMemo } from "react";

import * as api from "../../api";
import type { DiagramStep } from "../../diagram/diagramSteps";
import { logInfo, logWarn } from "../../logging";
import { artifactReviewKey, setFocusedHunk } from "../../state/draftDiscussion";
import { hunkPosition, hunkStateOf, reviewedHunkTotal } from "../../state/draftProposals";
import { storedStep, type AskedDiagramStep, type DiscussedEdit } from "../../state/hunkSubject";
import { hunksOf, rereadHunks } from "../../state/proposalHunks";
import { isUndecided, type DecisionContext, type PromptChangeProposal } from "../../types";
import { sourceHeadings } from "./outline";

/**
 * The callbacks of a host that shows the conversation of the proposal. The
 * Editor tab passes one while its column shows the Dashboard conversation.
 */
export interface EditorHunkHost {
  /** PCR-FR-LKWR: Discuss on an edit. The edit is held for discussion already. */
  onDiscussHunk: (edit: DiscussedEdit) => void;
  /** DCR-FR-JGBZ: Ask on a step of a drawn diagram. */
  onAskStep: (asked: AskedDiagramStep) => void;
  /** The nickname of the agent that answers, for **Ask**. */
  agentName: string;
  /** CTL-FR-FCTC: where the author decides, for each decision of the review. */
  decidedAt?: DecisionContext;
}

/** DSD-FR-NELW: a passage that the author asks about. */
export interface AskedPassage {
  /** The passage as the file spells it. */
  quote: string;
  /** The nearest heading above it, or null. */
  section: string | null;
}

/**
 * The Editor as a part of another surface, the side of the Dashboard
 * (DSD-FR-POHR). It draws the document column alone: the text with the review
 * in place, the review bar at its foot, the find panel while it is open, and
 * the zoom. It has no toolbar row, no discussion column, and no action control.
 * It works on the edit session of the file in `sessions`, so pass the store of
 * the shell: the side and the tab then show one text with one history.
 *
 * The host scrolls to an edit with `revealHunk(artifactReviewKey(path), hunkId)`.
 */
export interface EmbeddedEditor extends EditorHunkHost {
  /**
   * PCR-FR-BJGC, DSD-FR-UUQS: while edits wait, the text takes no typing, and
   * one line above it says so with their count.
   */
  lockWhileProposal: boolean;
  /**
   * DSD-FR-NELW: a selection of text then offers **Ask** with `agentName`, also
   * while the text is locked. Absent, a selection offers nothing.
   */
  onAskPassage?: (passage: AskedPassage) => void;
}

/** DSD-FR-NELW: the name of the section that holds `offset` of a Markdown source. */
export function sectionAt(source: string, offset: number): string | null {
  let name: string | null = null;
  for (const { target, text } of sourceHeadings(source)) {
    if (target.kind !== "source" || target.offset > offset) break;
    name = text || name;
  }
  return name;
}

/**
 * PCR-FR-HDMC, DSD-FR-OWCO: hold an undecided edit for discussion. Best-effort:
 * the question goes to the conversation also where the hold fails.
 */
function hold(proposal: PromptChangeProposal, hunkId: string): void {
  const state = hunkStateOf(proposal, hunkId);
  if (state === undefined || !isUndecided(state) || state === "discussing") return;
  void api
    .setPromptChangeHunkDiscussing(proposal.id, hunkId, true)
    .then(() => rereadHunks(proposal.id, "prompt"))
    .catch((error: unknown) => {
      logWarn(["frontend"], "an edit could not be held for its discussion", {
        proposalId: proposal.id,
        error: String(error),
      });
    });
}

/** The two routes of the review to a host, or null where the Editor has none. */
export function useHunkHost(
  artifactId: string,
  proposal: PromptChangeProposal | undefined,
  host: EditorHunkHost | undefined,
): {
  discuss: (hunkId: string) => void;
  askStep: (hunkId: string, step: DiagramStep, diagramName: string) => void;
} | null {
  return useMemo(() => {
    if (!host) return null;
    const take = (hunkId: string, what: "edit" | "step") => {
      if (!proposal) return null;
      setFocusedHunk(artifactReviewKey(artifactId), hunkId);
      hold(proposal, hunkId);
      logInfo(["frontend"], "an edit goes to the conversation of the host", {
        proposalId: proposal.id,
        what,
      });
      return { proposalId: proposal.id, hunkId, path: proposal.path };
    };
    return {
      discuss: (hunkId) => {
        const edit = take(hunkId, "edit");
        if (!edit || !proposal) return;
        const reading = hunksOf(proposal.id);
        const hunks = reading?.status === "read" ? reading.hunks.hunks : [];
        host.onDiscussHunk({
          ...edit,
          title: hunks.find((h) => h.id === hunkId)?.title ?? null,
          position: hunkPosition(proposal, hunkId),
          total: reviewedHunkTotal(proposal),
        });
      },
      askStep: (hunkId, step, diagramName) => {
        const edit = take(hunkId, "step");
        if (edit) host.onAskStep({ ...edit, diagramName, step: storedStep(step) });
      },
    };
  }, [artifactId, proposal, host]);
}
