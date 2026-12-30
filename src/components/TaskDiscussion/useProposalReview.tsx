/**
 * Reviewing a proposal inside the document it changes
 * (`../../../specifications/ui/DCR-task-change-review.md`, DCR-FR-GNRL;
 * `PCR-prompt-change-review.md` PCR-FR-QHZN).
 *
 * The one code path both proposal kinds take: the task review
 * (`../NewArtifactWorkspace/useTaskReview.tsx`) and the review of a prompt or
 * DOC file in its Editor tab (`../Editor/useArtifactReview.tsx`). Each passes
 * what is its own — which commands decide a change, which store holds the hunk
 * edits, and what the surface calls the document — and this builds the one
 * `EditorReview` the shared Editor renders in place.
 *
 * Every route to a decision goes through the one `decide` below — the chip, the
 * accelerators, and Accept the rest — so what a decision does, what it reports, and
 * what it leaves standing is one behaviour rather than three.
 */
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";

import { participantName } from "../../types";
import type { BatchStop, HunkCounts, HunkLedgerRow, Participant } from "../../types";
import {
  closeComparison,
  closeComparisonOf,
  comparisonRequest,
  openComparison,
  updateComparison,
  type ComparisonContent,
} from "../DiagramEditor/store";
import type { DiagramStep } from "../../diagram/diagramSteps";
import { mermaidTitle } from "../../diagram/flowchartSource";
import { diagramChangeOf } from "./diagramFence";
import { ReviewBar } from "./ReviewBar";
import type { DiagramSide } from "./diagramStepMarks";
import { stepTo, useHunkNavigation } from "./useHunkNavigation";
import type { EditorReview, ReviewHunk } from "../Editor/props";
import { hunkKey, type CandidateBufferStore } from "../../state/candidateBuffers";
import { revealHunk, setFocusedHunk, useTaskReviewState } from "../../state/taskDiscussion";
import {
  hunkPosition,
  hunkStateOf,
  isWithdrawn,
  nextUndecidedAfter,
  undecidedHunks,
  visitedHunks,
} from "../../state/taskProposals";
import {
  holdHunkReads,
  rereadHunks,
  useProposalHunks,
  type HunkSource,
} from "../../state/proposalHunks";
import { requestDiscussionFoot } from "../../state/discussionSession";
import { logDebug, logInfo } from "../../logging";

/**
 * DCR-FR-31: why Accept is off for a change whose text the prompt lacks.
 * PVC-FR-VBPY: the review calls one hunk an edit.
 */
const LOST_REASON = "The text this edit alters is no longer in the prompt";

/**
 * DCR-FR-GAFN: whether the state of a hunk ends the pop-up that opened on it.
 * A decision made elsewhere does. A hunk held for discussion is still undecided.
 */
function leavesComparison(state: string, openedState: string): boolean {
  if (state === "accepted" || state === "withdrawn") return true;
  return state === "rejected" && openedState !== "rejected";
}

/** DCR-FR-JGBZ: the name of a drawn diagram: its own title, else that of its edit. */
function diagramNameOf(hunk: ReviewHunk): string {
  const { kind, newSource, oldSource } = hunk.diagram ?? {};
  const own = kind === "mermaid" && (mermaidTitle(newSource ?? "") ?? mermaidTitle(oldSource ?? ""));
  return own || hunk.title || `Edit ${hunk.position}`;
}

/** DCR-FR-GNRL: what the review reads of a proposal, of either kind. */
export interface ReviewableProposal {
  id: string;
  /** The discussion the proposal was made in (CVP-FR-CUKV). */
  threadId: string;
  agent: Participant;
  hunkCount: number;
  counts: HunkCounts;
  ledger: HunkLedgerRow[];
}

/** DCR-FR-GNRL: what one kind of proposal lends the review. */
export interface ProposalReviewKind<P extends ReviewableProposal> {
  /** Which command reads the proposal's changes. */
  source: HunkSource;
  /** The key of the review state: a task id, or `artifactReviewKey`. */
  reviewKey: string;
  /** The store the author's hunk edits are held in. */
  buffers: CandidateBufferStore;
  /** What the surface calls the document: "task" or "file". */
  noun: "task" | "file";
  /**
   * DCR-FR-13 / PCR-FR-AXPW: decide one change. Resolves `false` when the kind
   * handled a refusal itself and nothing more is to be done.
   */
  decide: (proposal: P, hunkId: string, how: "accept" | "reject") => Promise<boolean>;
  /**
   * DCR-FR-CXZG: accept the named changes, in order, as one batch. Resolves
   * the change the batch stopped at, `undefined` when nothing stopped it, or
   * `null` when nothing was decided and the kind handled that itself (a
   * cancel). Rejects when the backend refused the whole batch. A kind without
   * it accepts the changes one by one.
   */
  acceptMany?: (proposal: P, hunkIds: string[]) => Promise<BatchStop | undefined | null>;
  /** DCR-FR-CXZG: reject every change still undecided, as one operation. */
  decline: (proposal: P) => Promise<void>;
  /** DCR-FR-16: a typed refusal in words. */
  message: (error: string) => string;
  /** PCR-FR-KDGK: the line that says where an accepted change goes. A task has none. */
  destination?: (proposal: P, busy: boolean) => ReactNode;
}

export function useProposalReview<P extends ReviewableProposal>({
  kind,
  proposal: pendingProposal,
  locked,
  viewingVersion,
  onDiscussHunk,
  onAskStep,
}: {
  kind: ProposalReviewKind<P>;
  /** DCP-FR-04 / PCP-FR-04: the one undecided proposal, if there is one. */
  proposal: P | undefined;
  /** A run holds the document, so nothing here may write it. */
  locked: boolean;
  /** NAW-FR-09: a past version is read-only, so it carries no review bar. */
  viewingVersion: boolean;
  /** DCR-FR-MTFD: open, or show, the discussion of one change. */
  onDiscussHunk: (hunkId: string) => void;
  /** DCR-FR-JGBZ: ask about one step of the diagram of a change. */
  onAskStep?: (hunkId: string, step: DiagramStep, diagramName: string) => void;
}): EditorReview | undefined {
  const { reviewKey, buffers, source, noun } = kind;
  const view = useTaskReviewState(reviewKey);

  /**
   * DCR-FR-08: the changes the standing proposal holds, read when the tab opens
   * on a document that has one and re-read when the backend reports one
   * changed. A document holding no proposal costs no read.
   */
  const hunkReading = useProposalHunks(pendingProposal?.id ?? null, source);
  /** DCR-FR-16: the typed error of the last refused decision. */
  const [decisionError, setDecisionError] = useState<string | null>(null);
  /**
   * DCR-FR-25: the author's own rewrites of the proposed changes, held in the
   * buffer store so an edit survives the tab being closed and reopened. This is
   * only the subscription that makes the surface follow it.
   */
  const hunkBufferVersion = useSyncExternalStore(
    buffers.subscribe,
    buffers.getVersion,
    buffers.getVersion,
  );
  /** A decision is in flight, so every decision control is off. */
  const [deciding, setDeciding] = useState(false);
  /**
   * DCR-FR-APBE: the hunks that draw the current diagram, each with the new
   * source it had then. An answer that changes the diagram shows it again.
   */
  const [currentSides, setCurrentSides] = useState<ReadonlyMap<string, string | null>>(new Map());

  /** DCR-FR-05: the proposal's changes as the document column needs them. */
  const reviewHunks: ReviewHunk[] = useMemo(() => {
    if (pendingProposal === undefined) return [];
    if (hunkReading?.status !== "read") return [];
    const { hunks, resolutions, legacy } = hunkReading.hunks;
    const agent = participantName(pendingProposal.agent);
    // DCR-FR-OZVU: a withdrawn change is hidden in review. It is dropped here,
    // so no decoration, gutter mark, chip, count, or move can reach it. The
    // resolution is kept with its change, because the two lists are parallel.
    const shown = hunks
      .map((hunk, at) => ({
        hunk,
        lost: resolutions[at]?.kind === "lost",
        state: hunkStateOf(pendingProposal, hunk.id) ?? "pending",
      }))
      .filter((entry) => !isWithdrawn(entry.state));
    return shown.map(({ hunk, lost, state }, at) => {
      // DCR-FR-JKVA: the kind and the source of each diagram, read from the
      // fence text.
      const diagram = hunk.diagram ? diagramChangeOf(hunk) : undefined;
      const current = diagram !== undefined && currentSides.get(hunk.id) === diagram.newSource;
      return {
        id: hunk.id,
        kind: hunk.kind,
        state,
        before: hunk.before ?? "",
        after: hunk.after ?? "",
        lead: hunk.anchor.lead,
        trail: hunk.anchor.trail,
        hint: hunk.anchor.hint_start,
        lost,
        position: at + 1,
        total: shown.length,
        agent,
        // DCR-FR-25: what the author has written into this change, if anything.
        // DCR-FR-WTCQ: a diagram hunk is never edited, so it holds no edit.
        draft:
          hunkBufferVersion >= 0 && !hunk.diagram
            ? buffers.get(hunkKey(pendingProposal.id, hunk.id))?.text
            : undefined,
        // DCR-FR-KDSV / PCR-FR-LGVY: a legacy proposal is one change covering
        // the whole document and accepts no edit to it.
        // DCR-FR-WTCQ: nor does a diagram hunk.
        editable: !legacy && !hunk.diagram,
        diagram,
        side: current ? ("current" as const) : undefined,
        title: hunk.title,
      };
    });
    // `hunkBufferVersion` stands in for the mutable buffer store.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pendingProposal, hunkReading, hunkBufferVersion, buffers, currentSides]);

  /** DCR-FR-11: the changes still to decide, as the record knows them. */
  const undecidedRows = useMemo(
    () => (pendingProposal ? undecidedHunks(pendingProposal) : []),
    [pendingProposal],
  );
  /** DCR-FR-QPRV: the changes a move visits, a rejected one included. */
  const visitedRows = useMemo(
    () => (pendingProposal ? visitedHunks(pendingProposal) : []),
    [pendingProposal],
  );

  /**
   * DCR-FR-05: the change the review is on — the first undecided one until the
   * author moves.
   */
  const focusedHunkId =
    view.focusedHunkId !== null &&
    visitedRows.some((row) => row.id === view.focusedHunkId)
      ? view.focusedHunkId
      : (undecidedRows[0]?.id ?? null);

  const proposalId = pendingProposal?.id ?? null;

  /** DCR-FR-13 / DCR-FR-14: one decision, about one change. */
  const decide = useCallback(
    async (hunkId: string, how: "accept" | "reject", options?: { reread?: boolean }) => {
      if (pendingProposal === undefined) return false;
      const id = pendingProposal.id;
      setDeciding(true);
      setDecisionError(null);
      const key = hunkKey(id, hunkId);
      try {
        // DCR-FR-26 / DCR-FR-29: an edit still resting is brought forward by the
        // decision, so the text that is accepted is the text on screen. A write
        // that did not land stops the decision.
        const landed = await buffers.flush(key);
        if (!landed) {
          setDecisionError(
            buffers.get(key)?.conflict
              ? "This edit has been rewritten elsewhere since you changed it. Choose which text to keep before deciding it."
              : "Your rewrite of this edit could not be written, so it has not been decided.",
          );
          return false;
        }
        if (!(await kind.decide(pendingProposal, hunkId, how))) return false;
        // CVP-FR-CUKV / DCR-FR-15: a decision is a post of the author, so the
        // proposal's discussion follows again.
        requestDiscussionFoot(pendingProposal.threadId);
        // DCR-FR-25: the change is decided, so there is nothing left to edit.
        buffers.drop(key);
        // DCR-FR-12: the review moves to the **next** undecided change, chosen
        // from the ledger as it stood when the decision was made.
        setFocusedHunk(reviewKey, nextUndecidedAfter(pendingProposal, hunkId));
        // DCR-FR-WBJL: Accept the rest reads the changes once, after its last decision.
        if (options?.reread !== false) rereadHunks(id, source);
        return true;
      } catch (e) {
        // DCR-FR-16: the document is byte-for-byte what it was and every change
        // is where it was. The decision is retried without retyping anything.
        setDecisionError(kind.message(String(e)));
        return false;
      } finally {
        setDeciding(false);
      }
    },
    [pendingProposal, buffers, kind, reviewKey, source],
  );

  const acceptHunk = useCallback(
    (hunkId: string) => {
      // DCR-FR-NYDA: the surface offers no decision on a withdrawn change.
      if (pendingProposal && isWithdrawn(hunkStateOf(pendingProposal, hunkId))) return;
      void decide(hunkId, "accept");
    },
    [decide, pendingProposal],
  );
  /**
   * DCR-FR-OLDZ: the decision of the comparison pop-up. It is the operation of
   * the chip, and tells the pop-up whether the hunk is decided.
   */
  const decideFromPopup = useCallback(
    (hunkId: string, how: "accept" | "reject"): Promise<boolean> => {
      const state = pendingProposal ? hunkStateOf(pendingProposal, hunkId) : undefined;
      if (isWithdrawn(state)) return Promise.resolve(false);
      // DCR-FR-12: a rejected change offers no Reject.
      if (how === "reject" && state === "rejected") return Promise.resolve(false);
      return decide(hunkId, how);
    },
    [decide, pendingProposal],
  );
  const rejectHunk = useCallback(
    (hunkId: string) => {
      // DCR-FR-12: a rejected change offers no Reject, so its accelerator does
      // nothing either; the backend would refuse it. DCR-FR-NYDA: a withdrawn
      // change takes no decision.
      const state = pendingProposal ? hunkStateOf(pendingProposal, hunkId) : undefined;
      if (state === "rejected" || isWithdrawn(state)) return;
      void decide(hunkId, "reject");
    },
    [decide, pendingProposal],
  );

  /**
   * DCR-FR-CXZG: accept every undecided change with one call, in order. The
   * batch stops at the first refusal and leaves that change and the ones after
   * it undecided. DCR-FR-WBJL: the changes are read again once, after the call.
   */
  const acceptAll = useCallback(async () => {
    if (pendingProposal === undefined) return;
    const id = pendingProposal.id;
    const acceptMany = kind.acceptMany;
    // DCR-FR-WBJL: the event of the batch starts no read while it runs.
    const release = holdHunkReads(id);
    let landed = false;
    if (acceptMany === undefined) {
      // A kind with no batch operation decides the changes one by one.
      try {
        for (const row of undecidedRows) {
          if (!(await decide(row.id, "accept", { reread: false }))) return;
          landed = true;
        }
      } finally {
        release(landed);
      }
      return;
    }
    setDeciding(true);
    setDecisionError(null);
    try {
      // DCR-FR-26 / DCR-FR-29: each edit still resting is brought forward
      // first. A write that did not land ends the batch before that change.
      const ids: string[] = [];
      let unwritten: string | null = null;
      for (const row of undecidedRows) {
        const key = hunkKey(id, row.id);
        if (!(await buffers.flush(key))) {
          unwritten = buffers.get(key)?.conflict
            ? "This edit has been rewritten elsewhere since you changed it. Choose which text to keep before deciding it."
            : "Your rewrite of this edit could not be written, so it has not been decided.";
          setFocusedHunk(reviewKey, row.id);
          break;
        }
        ids.push(row.id);
      }
      if (ids.length === 0) {
        if (unwritten !== null) setDecisionError(unwritten);
        return;
      }
      const stopped = await acceptMany(pendingProposal, ids);
      if (stopped === null) return;
      landed = true;
      // CVP-FR-CUKV / DCR-FR-15: a decision is a post of the author.
      requestDiscussionFoot(pendingProposal.threadId);
      const stopAt = stopped === undefined ? ids.length : ids.indexOf(stopped.hunkId);
      const accepted = stopAt === -1 ? ids : ids.slice(0, stopAt);
      // DCR-FR-25: a decided change has nothing left to edit.
      for (const hunkId of accepted) buffers.drop(hunkKey(id, hunkId));
      logInfo(["frontend"], "accepted the changes of a proposal as one batch", {
        proposalId: id,
        asked: ids.length,
        accepted: accepted.length,
        stopped: stopped?.error ?? null,
      });
      if (stopped !== undefined) {
        // DCR-FR-CXZG / DCR-FR-16: the refusal is stated, and the review moves
        // to the change that stopped the batch.
        setDecisionError(kind.message(stopped.error));
        setFocusedHunk(reviewKey, stopped.hunkId);
      } else if (unwritten !== null) {
        setDecisionError(unwritten);
      } else {
        // Every undecided change landed: the review rests on none of them.
        setFocusedHunk(reviewKey, null);
      }
    } catch (e) {
      // DCR-FR-16: the batch was refused whole, so nothing changed.
      setDecisionError(kind.message(String(e)));
    } finally {
      setDeciding(false);
      release(landed);
    }
  }, [undecidedRows, decide, pendingProposal, kind, buffers, reviewKey]);

  /** DCR-FR-CXZG: reject every change still undecided, as one operation. */
  const rejectAll = useCallback(async () => {
    if (pendingProposal === undefined) return;
    setDeciding(true);
    setDecisionError(null);
    try {
      await kind.decline(pendingProposal);
      requestDiscussionFoot(pendingProposal.threadId);
      rereadHunks(pendingProposal.id, source);
    } catch (e) {
      setDecisionError(kind.message(String(e)));
    } finally {
      setDeciding(false);
    }
  }, [pendingProposal, kind, source]);

  /**
   * DCR-FR-24 / DCR-FR-26: the author rewrote a change's proposed text. It
   * rests briefly and then writes itself into proposal storage — and that write
   * is not a change to the document.
   */
  const editHunk = useCallback(
    (hunkId: string, after: string) => {
      if (proposalId === null) return;
      const key = hunkKey(proposalId, hunkId);
      const hunk = reviewHunks.find((h) => h.id === hunkId);
      // DCR-FR-NYDA: no edit on a change the review does not show.
      // DCR-FR-WTCQ: and none on a diagram hunk, which is not edited.
      if (hunk === undefined || hunk.diagram) return;
      // DCR-FR-25: the buffer is adopted from the agent's own text the first
      // time the author touches it, and never afterwards.
      if (!buffers.get(key)) {
        buffers.adopt(
          key,
          hunk.after,
          hunkReading?.status === "read" ? hunkReading.hunks.checksum : "",
        );
      }
      buffers.edit(key, after);
    },
    [proposalId, reviewHunks, hunkReading, buffers],
  );

  /** DCR-FR-11 / DCR-FR-30: the changes a move steps through, as ids alone. */
  const movable = useMemo(() => visitedRows.map((row) => ({ id: row.id })), [visitedRows]);

  // DCR-FR-30: the move accelerators, live only while there is a proposal.
  useHunkNavigation({
    reviewKey,
    hunks: movable,
    focused: focusedHunkId,
    active: pendingProposal !== undefined && !locked,
  });

  /** DCR-FR-31: the changes the document could draw, as it reported them. */
  const [placedIds, setPlacedIds] = useState<string[]>([]);
  const onPlaced = useCallback((ids: string[]) => {
    setPlacedIds((prev) =>
      prev.length === ids.length && prev.every((id, i) => id === ids[i]) ? prev : ids,
    );
  }, []);
  const undrawnHunkId =
    reviewHunks.length > 0 && focusedHunkId !== null && !placedIds.includes(focusedHunkId)
      ? focusedHunkId
      : null;

  /** DCR-FR-11: the bar's controls move by exactly the accelerators' rule. */
  const moveTo = useCallback(
    (step: 1 | -1) => {
      const next = stepTo(movable, focusedHunkId, step);
      if (next !== null) setFocusedHunk(reviewKey, next);
    },
    [movable, focusedHunkId, reviewKey],
  );

  /** DCR-FR-29: the unresolved edit conflict on the change under review. */
  const conflict = useMemo(() => {
    if (proposalId === null || focusedHunkId === null) return null;
    const key = hunkKey(proposalId, focusedHunkId);
    if (hunkBufferVersion < 0) return null;
    if (!buffers.get(key)?.conflict) return null;
    const stored = reviewHunks.find((h) => h.id === focusedHunkId)?.after ?? "";
    const checksum = hunkReading?.status === "read" ? hunkReading.hunks.checksum : "";
    return {
      onKeep: () => buffers.resolveCandidate(key, "keep", { content: stored, checksum }),
      onTake: () => buffers.resolveCandidate(key, "take", { content: stored, checksum }),
    };
    // `hunkBufferVersion` stands in for the mutable buffer store.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [proposalId, focusedHunkId, hunkBufferVersion, reviewHunks, hunkReading, buffers]);

  /** DCR-FR-12: a decision cannot start now. */
  const busy = deciding || locked || conflict !== null;

  /** DCR-FR-ESIY: what the comparison pop-up shows and does for one hunk. */
  const comparisonContent = useCallback(
    (hunk: ReviewHunk): ComparisonContent => ({
      hunkId: hunk.id,
      kind: hunk.diagram?.kind ?? "mermaid",
      oldSource: hunk.diagram?.oldSource ?? null,
      newSource: hunk.diagram?.newSource ?? null,
      canReject: hunk.state !== "rejected",
      // DCR-FR-31: Accept is off for a change that the prompt cannot take.
      acceptBlocked: hunk.lost ? LOST_REASON : null,
      busy,
      error: decisionError,
      onAccept: () => decideFromPopup(hunk.id, "accept"),
      onReject: () => decideFromPopup(hunk.id, "reject"),
    }),
    [busy, decisionError, decideFromPopup],
  );

  const showSide = useCallback(
    (hunkId: string, side: DiagramSide) => {
      const source = reviewHunks.find((h) => h.id === hunkId)?.diagram?.newSource;
      if (source === undefined) return;
      setCurrentSides((held) => {
        const next = new Map(held);
        if (side === "current") next.set(hunkId, source);
        else next.delete(hunkId);
        return next;
      });
      logDebug(["frontend"], "a diagram edit shows a diagram", { hunkId, side });
    },
    [reviewHunks],
  );
  const askStep = useCallback(
    (hunkId: string, step: DiagramStep) => {
      const hunk = reviewHunks.find((h) => h.id === hunkId);
      if (hunk) onAskStep?.(hunkId, step, diagramNameOf(hunk));
    },
    [reviewHunks, onAskStep],
  );

  const comparisonOwner = proposalId === null ? null : `${reviewKey}:${proposalId}`;

  /**
   * DCR-FR-ESIY, DCR-FR-TLXH: Compare opens the pop-up of a diagram hunk, and
   * Zoom opens the viewer of its new diagram. Both follow the proposal.
   */
  const openHunkOverlay = useCallback(
    (
      mode: "compare" | "zoom",
      hunkId: string,
      opener: HTMLElement | null,
      fallback: HTMLElement | null,
    ) => {
      const hunk = reviewHunks.find((h) => h.id === hunkId);
      if (hunk === undefined || !hunk.diagram || comparisonOwner === null) return;
      // A removal has no new diagram to zoom in on.
      if (mode === "zoom" && hunk.diagram.newSource === null) return;
      openComparison(comparisonOwner, hunk.state, comparisonContent(hunk), opener, fallback, mode);
    },
    [reviewHunks, comparisonOwner, comparisonContent],
  );
  const compareHunk = useCallback(
    (hunkId: string, opener: HTMLElement | null, fallback: HTMLElement | null) =>
      openHunkOverlay("compare", hunkId, opener, fallback),
    [openHunkOverlay],
  );
  const zoomHunk = useCallback(
    (hunkId: string, opener: HTMLElement | null, fallback: HTMLElement | null) =>
      openHunkOverlay("zoom", hunkId, opener, fallback),
    [openHunkOverlay],
  );

  // DCR-FR-GAFN: the pop-up follows the proposal. A hunk decided elsewhere or
  // withdrawn, a proposal that is resolved, and the end of the review close it,
  // and an update of the hunk draws the new source in it.
  useEffect(() => {
    const open = comparisonRequest();
    if (open === null || !open.owner.startsWith(`${reviewKey}:`)) return;
    if (comparisonOwner === null || open.owner !== comparisonOwner) {
      closeComparisonOf(open.owner, "review-ended");
      return;
    }
    // The changes are read again after a decision or an update. What the review
    // holds in between is not the proposal's end.
    if (hunkReading?.status !== "read") return;
    const hunk = reviewHunks.find((h) => h.id === open.content.hunkId);
    if (hunk === undefined || !hunk.diagram || leavesComparison(hunk.state, open.openedState)) {
      closeComparison("hunk-decided");
      return;
    }
    updateComparison(comparisonOwner, comparisonContent(hunk));
  }, [reviewKey, comparisonOwner, hunkReading, reviewHunks, comparisonContent]);

  // The pop-up of a review that is gone has nothing to follow.
  useEffect(
    () => () => {
      const open = comparisonRequest();
      if (open?.owner.startsWith(`${reviewKey}:`)) closeComparisonOf(open.owner, "review-ended");
    },
    [reviewKey],
  );

  /**
   * DCR-FR-27: what the surface says about the document, in words — nothing
   * has happened yet; the author has rewritten a change and still nothing has
   * happened; or a change has landed.
   */
  const standing = useMemo(() => {
    const accepted = pendingProposal?.counts?.accepted ?? 0;
    // PVC-FR-VBPY: one hunk of the proposal is an edit.
    const item = noun === "task" ? "task" : "file";
    const subject = noun === "task" ? "The prompt" : "The file";
    if (accepted > 0) {
      return accepted === 1
        ? `1 edit accepted into this ${item}`
        : `${accepted} edits accepted into this ${item}`;
    }
    if (reviewHunks.some((h) => h.draft != null && h.draft !== h.after)) {
      return `You have rewritten a proposed edit. ${subject} has not changed.`;
    }
    return `${subject} has not changed.`;
  }, [pendingProposal, reviewHunks, noun]);

  if (pendingProposal === undefined) return undefined;
  /** DCR-FR-05: what the editing surface needs to render the review in place. */
  return {
    proposalId: pendingProposal.id,
    hunks: reviewHunks,
    focused: focusedHunkId,
    reveal: view.hunkReveal,
    // DCR-FR-29: a change with an unresolved edit is not decided until the
    // author has said which text survives.
    busy,
    onFocus: (hunkId) => setFocusedHunk(reviewKey, hunkId),
    // DCR-FR-BQNL: a mark of the gutter map also scrolls to the change that
    // the review is on already, which a focus alone does not do.
    onReveal: (hunkId) => revealHunk(reviewKey, hunkId),
    onAccept: acceptHunk,
    onReject: rejectHunk,
    onDiscuss: onDiscussHunk,
    onEdit: editHunk,
    onCompare: compareHunk,
    onZoom: zoomHunk,
    onShowSide: showSide,
    onAskStep: onAskStep ? askStep : undefined,
    // DCR-FR-11: the review bar, at the foot of the document column.
    bar: !viewingVersion ? (
      <ReviewBar
        proposal={pendingProposal}
        position={focusedHunkId === null ? 0 : hunkPosition(pendingProposal, focusedHunkId)}
        busy={deciding || locked}
        error={decisionError}
        conflict={conflict}
        standing={standing}
        destination={undecidedRows.length > 0 ? kind.destination?.(pendingProposal, deciding || locked) : null}
        title={reviewHunks.find((h) => h.id === focusedHunkId)?.title ?? null}
        undrawn={undrawnHunkId !== null && undrawnHunkId === focusedHunkId}
        canPrevious={stepTo(movable, focusedHunkId, -1) !== null}
        canNext={stepTo(movable, focusedHunkId, 1) !== null}
        onPrevious={() => moveTo(-1)}
        onNext={() => moveTo(1)}
        onAcceptAll={() => void acceptAll()}
        onRejectAll={() => void rejectAll()}
      />
    ) : null,
    onPlaced,
  };
}
