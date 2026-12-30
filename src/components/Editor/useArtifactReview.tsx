/**
 * Reviewing a proposal to a prompt or DOC file in place, in its Editor tab
 * (`../../../specifications/ui/PCR-prompt-change-review.md` PCR-FR-QHZN,
 * PCR-FR-AXPW, PCR-FR-LGVY, PCR-FR-14, PCR-FR-15; `DCR-task-change-review.md`
 * DCR-FR-GNRL).
 *
 * The review is the task's (`../TaskDiscussion/useProposalReview.tsx`): the
 * same decorations, chip, review bar, gutter map, keys, and hunk edits. What is
 * the file's own is here — the prompt module's commands, and the order an
 * acceptance takes against the tab's edit session.
 */
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { fileDecisionMessage } from "../TaskDiscussion/messages";
import { dispatchDecision } from "../TaskDiscussion/decisionDispatch";
import {
  useProposalReview,
  type ProposalReviewKind,
} from "../TaskDiscussion/useProposalReview";
import { promptHunkCandidateBuffers } from "../../state/candidateBuffers";
import { artifactReviewKey } from "../../state/taskDiscussion";
import type { EditSessionStore } from "../../state/editSessions";
import { acceptAtDestination, isElsewhere, waitingEdits } from "../../state/editDestinations";
import { runMainBranchWrite, WRITE_CANCELLED } from "../../state/mainBranchWrite";
import { openLanded } from "../../state/streamFiles";
import { notePromptProposalChanged } from "../../state/promptProposals";
import {
  PROMPT_PROPOSAL_ERRORS,
  type DecisionContext,
  type EditDestination,
  type ProjectAgent,
  type PromptChangeProposal,
  type PromptDecisionOutcome,
} from "../../types";
import type { DiagramStep } from "../../diagram/diagramSteps";
import { DestinationLine } from "../EditRedirect";
import { AcceptedEdits } from "./AcceptedEdits";
import type { EditorReview } from "./props";

/** PCR-FR-XKKQ: a text that is not on the branch of the destination has its own words. */
const refusalAt = (error: string, elsewhere: boolean): string =>
  elsewhere && error.includes(PROMPT_PROPOSAL_ERRORS.anchorLost) ? PROMPT_PROPOSAL_ERRORS.notOnBranch : error;

type Decided = "accepted" | "rejected" | "declined" | "undone";

/** What the ledger of a proposal and its last acceptance say, as one text. */
const decisionsOf = (p: PromptChangeProposal) =>
  p.ledger.map((h) => (h.state === "accepted" || h.state === "rejected" ? `${h.id}:${h.state}` : "")).join();

/**
 * PCR-FR-DMKE: the proposal whose last acceptance the foot offers to take back.
 * An acceptance starts the offer, on whichever surface it was made. The next
 * decision ends it, and so does the close of the tab.
 */
function useUndoOffer({
  artifactId,
  sessions,
  proposals,
  enabled,
}: {
  artifactId: string;
  sessions: EditSessionStore;
  proposals: readonly PromptChangeProposal[];
  enabled: boolean;
}): PromptChangeProposal | null {
  const seen = useRef<Map<string, { decisions: string; undoable: string }>>(new Map());
  useEffect(() => {
    const before = seen.current;
    seen.current = new Map(
      proposals.map((p) => [p.id, { decisions: decisionsOf(p), undoable: (p.undoable ?? []).join() }]),
    );
    if (!enabled) return;
    for (const p of proposals) {
      const was = before.get(p.id);
      const now = seen.current.get(p.id);
      if (!was || !now || was.decisions === now.decisions) continue;
      const offer = now.undoable !== "" && now.undoable !== was.undoable ? p.id : null;
      if (sessions.get(artifactId)?.undoOffer !== offer) sessions.update(artifactId, { undoOffer: offer });
    }
  }, [proposals, enabled, sessions, artifactId]);
  const offer = enabled ? sessions.get(artifactId)?.undoOffer : null;
  return proposals.find((p) => p.id === offer && (p.undoable?.length ?? 0) > 0) ?? null;
}

/** PCR-FR-14: tell the conversation what was decided. Best-effort. */
function dispatchOutcome(
  proposal: PromptChangeProposal,
  outcome: PromptDecisionOutcome,
  agents: readonly ProjectAgent[],
): void {
  void dispatchDecision(proposal, outcome, undefined, agents, "").catch((error: unknown) => {
    logWarn(["ai", "frontend"], "could not tell the agents what was decided", {
      proposalId: proposal.id,
      threadId: proposal.threadId,
      error: String(error),
    });
  });
}

/**
 * PCR-FR-15: what an acceptance answers when it landed with its decision
 * comment still owed. It is not a refusal.
 */
const OWED: unique symbol = Symbol("owed");

export function useArtifactReview({
  artifactId,
  sessions,
  proposal,
  proposals,
  enabled,
  locked,
  onDiscussHunk,
  onAskStep,
  decidedAt,
  agents,
}: {
  artifactId: string;
  /** PCR-FR-AXPW: the tab's edit session store. */
  sessions: EditSessionStore;
  /** PCP-FR-04: the file's one undecided proposal, if it has one. */
  proposal: PromptChangeProposal | undefined;
  /** PCR-FR-15: every proposal of the file, for one whose comment is owed. */
  proposals: readonly PromptChangeProposal[];
  /** False where the host passes a review of its own (the task column). */
  enabled: boolean;
  /** The surface takes no edits, so nothing here may write the file. */
  locked: boolean;
  /** PCR-FR-HDMC: open, or show, the discussion of one change. */
  onDiscussHunk: (hunkId: string) => void;
  /** DCR-FR-JGBZ: ask about one step of the diagram of a change. */
  onAskStep: (hunkId: string, step: DiagramStep, diagramName: string) => void;
  /** CTL-FR-FCTC: the conversation that the author decides in, where there is one. */
  decidedAt?: DecisionContext;
  /** PCR-FR-14: the project's agents, for the decision's own dispatch. */
  agents: readonly ProjectAgent[];
}): { review: EditorReview | undefined; footer: ReactNode } {
  /** PCR-FR-15: the proposal whose acceptance landed with its comment owed. */
  const [owedHere, setOwedHere] = useState<PromptChangeProposal | null>(null);
  const [retrying, setRetrying] = useState(false);
  /** PCR-FR-LAGZ: the changes that this surface accepted itself. */
  const acceptedHere = useRef(new Set<string>());
  /** PCR-FR-DMKE: the proposals that this surface took the last acceptance of back. */
  const undoneHere = useRef(new Set<string>());
  const at = useRef(decidedAt);
  at.current = decidedAt;
  const kind = useMemo<ProposalReviewKind<PromptChangeProposal>>(
    () => ({
      source: "prompt",
      reviewKey: artifactReviewKey(artifactId),
      buffers: promptHunkCandidateBuffers,
      noun: "file",
      message: fileDecisionMessage,
      decide: async (pending, hunkId, how) => {
        if (how === "reject") {
          // PCP-FR-RJHN: a rejection writes nothing to the file.
          const outcome = await api.rejectPromptChangeHunk(pending.id, hunkId, null, at.current);
          settle(pending, outcome, "rejected");
          return true;
        }
        return (await accept(pending, [hunkId], (place) =>
          api.acceptPromptChangeHunk(pending.id, hunkId, null, at.current, place),
        )) !== null;
      },
      // DCR-FR-CXZG / PCP-FR-ZIHB: Accept the rest is one acceptance, so the file
      // is written once and the session reset once.
      acceptMany: async (pending, hunkIds) => {
        const outcome = await accept(pending, hunkIds, (place) =>
          api.acceptPromptChangeHunks(pending.id, hunkIds, null, at.current, place),
        );
        if (outcome === null) return null;
        if (outcome === OWED || !outcome.stopped) return undefined;
        const { stopped } = outcome;
        return { ...stopped, error: refusalAt(stopped.error, outcome.proposal.elsewhere != null) };
      },
      destination: (pending, busy) => <DestinationLine edits={waitingEdits(pending)} disabled={busy} />,
      decline: async (pending) => {
        const outcome = await api.declinePromptChangeProposal(pending.id, null, at.current);
        settle(pending, outcome, "declined");
      },
    }),
    // `accept` and `settle` read only these.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [artifactId, sessions, agents],
  );

  /**
   * PCR-FR-14: after a decision lands, the record moves on and the resolving
   * decision dispatches. The record is folded in from the outcome, so the
   * review follows at once; the event that also carries it changes nothing.
   */
  function settle(
    pending: PromptChangeProposal,
    outcome: PromptDecisionOutcome,
    how: Decided,
  ): void {
    notePromptProposalChanged({ artifactId, proposal: outcome.proposal });
    logInfo(["frontend"], "decided a change of a prompt proposal", {
      proposalId: pending.id,
      artifactId,
      how,
      resolved: outcome.resolved,
    });
    // PCR-FR-14 / PCP-FR-RSLV: only the resolving decision carries a comment
    // id, so only it dispatches.
    // PCR-FR-DMKE: an undo decides nothing that an agent has to answer.
    if (outcome.resolved && how !== "undone") dispatchOutcome(pending, outcome, agents);
  }

  /**
   * PCR-FR-AXPW: accept one change, in the order the requirement fixes.
   *
   * The session's pending write is brought forward and the session is
   * quiesced, so no write of the author's buffer races the acceptance; a
   * standing external-change modal is dismissed with neither resolution taken.
   * Then the acceptance. On success the session is reset to what the file now
   * holds. On a refusal the quiesce is lifted and the typed error is said.
   *
   * PCR-FR-DMKE: an undo writes the file too, so it takes the same order.
   */
  async function accept(
    pending: PromptChangeProposal,
    hunkIds: string[],
    call: (place: EditDestination | undefined) => Promise<PromptDecisionOutcome>,
    how: "accepted" | "undone" = "accepted",
  ): Promise<PromptDecisionOutcome | typeof OWED | null> {
    if (how === "undone") {
      const undo = () => write(pending, hunkIds, () => call(undefined), how, pending.elsewhere != null);
      const done = await runMainBranchWrite("accept_change", undo, { ensured: pending.elsewhere != null });
      return done === WRITE_CANCELLED ? null : done;
    }
    const edits = { proposalId: pending.id, fileName: pending.path.split("/").pop() ?? pending.path, count: hunkIds.length };
    const done = await acceptAtDestination(edits, (place) =>
      write(pending, hunkIds, () => call(place), how, isElsewhere(place)),
    );
    return done === WRITE_CANCELLED ? null : done;
  }

  /**
   * The write of an acceptance or of an undo, after its place and its confirmation
   * are settled. PCR-FR-ZSVJ: a write at another place leaves the session of this
   * file as it is.
   */
  async function write(
    pending: PromptChangeProposal,
    hunkIds: string[],
    call: () => Promise<PromptDecisionOutcome>,
    how: "accepted" | "undone",
    elsewhere: boolean,
  ): Promise<PromptDecisionOutcome | typeof OWED> {
    if (elsewhere) {
      for (const hunkId of hunkIds) acceptedHere.current.add(hunkId);
      try {
        const outcome = await call();
        settle(pending, outcome, how);
        return outcome;
      } catch (error) {
        if (String(error).includes(PROMPT_PROPOSAL_ERRORS.acceptanceIncomplete)) {
          setOwedHere(pending);
          return OWED;
        }
        for (const hunkId of hunkIds) acceptedHere.current.delete(hunkId);
        logWarn(["frontend"], "an edit was refused at its destination", { proposalId: pending.id, error: String(error) });
        throw new Error(refusalAt(String(error), true));
      }
    }
    const session = sessions.get(artifactId);
    // The author's typing reaches disk first, so the backend resolves the
    // change against the file the author is looking at.
    if (session && session.dirty && !session.conflict) {
      const flushed = await sessions.flush(artifactId);
      if (!flushed.ok) {
        logWarn(["frontend"], "the file could not be written before an acceptance", {
          artifactId,
          blocked: flushed.blocked ?? "unknown",
        });
        throw new Error(PROMPT_PROPOSAL_ERRORS.writeFailed);
      }
    }
    const release = sessions.holdExternalChanges(artifactId);
    /**
     * EXC-FR-UVJY: the session takes the file's new text. The acceptance has
     * landed already, so a reset that fails is logged and is not a refusal.
     */
    const reset = async () => {
      try {
        await sessions.resetRestored(artifactId);
      } catch (error) {
        logWarn(["frontend"], "the file could not be read again after an acceptance", {
          artifactId,
          error: String(error),
        });
      }
    };
    let outcome: PromptDecisionOutcome;
    try {
      await sessions.quiesce([artifactId]);
      sessions.dismissConflict(artifactId);
      for (const hunkId of hunkIds) acceptedHere.current.add(hunkId);
      outcome = await call();
      // PCP-FR-XTSA: the changes from the one that stopped the batch on were
      // not accepted here, so a later acceptance of them elsewhere is seen.
      const stopAt = outcome.stopped ? hunkIds.indexOf(outcome.stopped.hunkId) : -1;
      if (stopAt !== -1) {
        for (const hunkId of hunkIds.slice(stopAt)) acceptedHere.current.delete(hunkId);
      }
    } catch (error) {
      const reason = String(error);
      if (reason.includes(PROMPT_PROPOSAL_ERRORS.acceptanceIncomplete)) {
        // PCR-FR-15: not a refusal. The change is applied and the
        // conversation is not told yet, so the session takes the file's new
        // text and the retry is offered.
        await reset();
        release();
        logWarn(["frontend"], "a prompt change was applied with its comment owed", {
          proposalId: pending.id,
          artifactId,
        });
        setOwedHere(pending);
        return OWED;
      }
      // PCR-FR-LAGZ: nothing was accepted here, so an acceptance of the same
      // changes elsewhere is seen.
      for (const hunkId of hunkIds) acceptedHere.current.delete(hunkId);
      // PCR-FR-AXPW: a refusal resets nothing and lifts the quiesce.
      sessions.unquiesce(artifactId);
      release();
      logWarn(["frontend"], "a change of a prompt proposal was refused", {
        proposalId: pending.id,
        artifactId,
        error: reason,
      });
      throw error;
    }
    // PCR-FR-AXPW: the acceptance landed, so it is settled and dispatched
    // before the session is reset, and a reset that fails changes neither.
    settle(pending, outcome, how);
    try {
      await reset();
    } finally {
      release();
    }
    return outcome;
  }

  /**
   * PCR-FR-LAGZ, DPC-FR-TVKX: a change accepted elsewhere, such as by an agent's
   * tool, wrote the file. A session with no unsaved edit takes the file's text.
   * A session with an unsaved edit gets the external-change modal
   * (EXC-FR-QCNO), so the author chooses. The write went through the
   * self-write path, so the watch does not raise it.
   */
  // Per proposal: a proposal that this surface did not see before, such as
  // one that the first reading brings, holds no change accepted elsewhere.
  const seenAccepted = useRef<Map<string, Set<string>>>(new Map());
  // PCR-FR-ZSVJ: an acceptance at another place, and its undo, write another file.
  const seenElsewhere = useRef<ReadonlySet<string>>(new Set());
  useEffect(() => {
    const before = seenAccepted.current;
    const wasElsewhere = seenElsewhere.current;
    const isElsewhereNow = new Set(proposals.filter((p) => p.elsewhere).map((p) => p.id));
    seenElsewhere.current = isElsewhereNow;
    const now = new Map(
      proposals.map((p) => [
        p.id,
        new Set(p.ledger.filter((h) => h.state === "accepted").map((h) => h.id)),
      ]),
    );
    seenAccepted.current = now;
    if (!enabled) return;
    const elsewhere = [...now].flatMap(([id, accepted]) => {
      const seen = before.get(id);
      if (!seen) return [];
      // PCP-FR-NTEQ: an undo writes the file as an acceptance does.
      const taken = [...seen].filter((h) => !accepted.has(h));
      if (taken.length > 0) {
        for (const h of taken) acceptedHere.current.delete(h);
        return undoneHere.current.delete(id) || wasElsewhere.has(id) ? [] : taken;
      }
      if (isElsewhereNow.has(id)) return [];
      return [...accepted].filter((h) => !seen.has(h) && !acceptedHere.current.has(h));
    });
    if (elsewhere.length === 0) return;
    const session = sessions.get(artifactId);
    if (!session) return;
    if (session.dirty) {
      logInfo(["frontend"], "a change accepted elsewhere meets unsaved edits", {
        artifactId,
        changes: elsewhere.length,
      });
      void sessions.raiseWrittenElsewhere(artifactId);
      return;
    }
    logInfo(["frontend"], "a change accepted elsewhere resets the file session", {
      artifactId,
      changes: elsewhere.length,
    });
    void sessions.resetRestored(artifactId).catch((error: unknown) => {
      logWarn(["frontend"], "the file could not be read again after an acceptance elsewhere", {
        artifactId,
        error: String(error),
      });
    });
  }, [proposals, enabled, sessions, artifactId]);

  const undoable = useUndoOffer({ artifactId, sessions, proposals, enabled });

  const reviewed = useProposalReview({
    kind,
    proposal: enabled ? proposal : undefined,
    locked,
    viewingVersion: false,
    onDiscussHunk,
    onAskStep,
  });

  /**
   * PCR-FR-15: an owed comment, from this session's own acceptance or from a
   * record that says so. A record that no longer owes one clears it.
   */
  const owedRecord = proposals.find((p) => p.commentOwed);
  const knownOwed =
    owedHere !== null && proposals.find((p) => p.id === owedHere.id)?.commentOwed === false
      ? null
      : owedHere;
  const owed = enabled ? (owedRecord ?? knownOwed) : null;

  /**
   * PCR-FR-15: the retry invokes `complete_prompt_change_decision` and nothing
   * else — never a second acceptance. On success it dispatches (PCR-FR-14).
   */
  const retry = useCallback(() => {
    if (owed === null) return;
    setRetrying(true);
    void api
      .completePromptChangeDecision(owed.id)
      .then((outcome) => {
        notePromptProposalChanged({ artifactId, proposal: outcome.proposal });
        if (outcome.commentId === undefined) {
          logWarn(["frontend"], "a prompt decision comment is still owed", {
            proposalId: owed.id,
          });
          return;
        }
        setOwedHere(null);
        dispatchOutcome(owed, outcome, agents);
      })
      .catch((error: unknown) => {
        logWarn(["frontend"], "a prompt decision comment could not be completed", {
          proposalId: owed.id,
          error: String(error),
        });
      })
      .finally(() => setRetrying(false));
  }, [owed, artifactId, agents]);

  /**
   * PCR-FR-15: not a refusal. The change is applied and the conversation is not
   * told yet; the statement stands at the foot of the document column, where
   * the review bar stands, with the retry.
   */
  const owedNotice: ReactNode =
    owed !== null ? (
      <div className="dds-review" role="region" aria-label="Decision comment owed">
        <p className="dds-review__standing t-ui-xs" role="status" aria-live="polite">
          The change was applied to this file. The discussion has not been told yet.
        </p>
        <div className="dds-review__row">
          <div className="spacer" />
          <button className="btn btn--sm" disabled={retrying} onClick={retry}>
            Try again
          </button>
        </div>
      </div>
    ) : null;

  /** PCR-FR-DMKE: at the foot, above the review bar where the proposal still stands. */
  const accepted: ReactNode = undoable && (
    <AcceptedEdits
      key={undoable.id}
      count={undoable.undoable?.length ?? 0}
      landed={undoable.elsewhere ?? null}
      onOpen={openLanded(undoable.elsewhere, undoable.path)}
      onUndo={async () => {
        undoneHere.current.add(undoable.id);
        try {
          const undo = () => api.undoPromptChangeAcceptance(undoable.id, at.current);
          const outcome = await accept(undoable, [], undo, "undone");
          if (outcome === null) undoneHere.current.delete(undoable.id);
        } catch (error) {
          undoneHere.current.delete(undoable.id);
          throw error;
        }
      }}
    />
  );
  const review = useMemo(
    () => (reviewed && accepted ? { ...reviewed, bar: <>{accepted}{reviewed.bar}</> } : reviewed),
    // The line is new on each render, and it changes with these.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [reviewed, undoable],
  );
  const footer = accepted || owedNotice ? <>{accepted}{owedNotice}</> : null;

  return { review, footer };
}
