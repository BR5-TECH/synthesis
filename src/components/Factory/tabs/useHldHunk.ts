/**
 * The HLD hunk of a Reconcile finding (`RCT-reconcile-tab.md` RCT-FR-HZEN,
 * RCT-FR-YCKS, RCT-FR-CLEH): the proposal, its changes, the HLD file for the
 * line numbers, and the decisions on the terms of `PCR-prompt-change-review.md`.
 *
 * Accept writes the HLD file, so it asks for the main branch write
 * confirmation first (PCR-FR-AXPW, MBW-FR-DBGA). Reject writes nothing. Only
 * the decision that leaves no change undecided tells the conversation
 * (PCR-FR-14). An accept whose comment is owed offers the retry of PCR-FR-15.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../../api";
import { onPromptChangeProposalsChanged } from "../../../events";
import { logInfo, logWarn } from "../../../logging";
import { acceptAtDestination } from "../../../state/editDestinations";
import { WRITE_CANCELLED } from "../../../state/mainBranchWrite";
import { notePromptProposalChanged } from "../../../state/promptProposals";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import {
  isUndecided,
  PROMPT_PROPOSAL_ERRORS,
  type ProjectAgent,
  type PromptChangeProposal,
  type PromptDecisionOutcome,
  type ProposalHunks,
  type ReconcileFinding,
} from "../../../types";
import { dispatchDecision } from "../../TaskDiscussion/decisionDispatch";

export interface HldHunk {
  proposal: PromptChangeProposal | null;
  hunks: ProposalHunks | null;
  file: string | null;
  error: string | null;
  /** The index of the hunk the detail shows: the first undecided one. */
  current: number;
  /** RCT-FR-VAAP: a hunk of the proposal is still undecided, so A and R can act. */
  undecided: boolean;
  busy: boolean;
  /** PCR-FR-15: the accept landed and its comment is owed. */
  owed: boolean;
  accept: () => Promise<void>;
  reject: () => Promise<void>;
  retryOwed: () => Promise<void>;
}

export function useHldHunk(finding: ReconcileFinding | null, agents: readonly ProjectAgent[]): HldHunk {
  const ref = finding?.kind === "hld_hunk" ? finding.proposalRef : null;
  const proposalId = ref?.proposalId ?? null;
  const path = ref?.path ?? null;
  const [proposal, setProposal] = useState<PromptChangeProposal | null>(null);
  const [hunks, setHunks] = useState<ProposalHunks | null>(null);
  const [file, setFile] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [owed, setOwed] = useState(false);
  const seq = useRef(0);

  const read = useCallback(() => {
    if (!proposalId || !path) return;
    const mine = ++seq.current;
    // The HLD editor names an HLD file by its path (HLE), so the path is its artifact id.
    Promise.all([
      api.listPromptChangeProposals(path),
      api.loadPromptChangeProposalHunks(proposalId),
      api.loadArtifactContentsById(path).then((c) => c.body).catch(() => null),
    ]).then(
      ([all, read, body]) => {
        if (mine !== seq.current) return;
        setProposal(all.find((p) => p.id === proposalId) ?? null);
        setHunks(read);
        setFile(body);
        setError(null);
      },
      (e: unknown) => {
        if (mine !== seq.current) return;
        logWarn(["frontend"], "reconcile hunk read failed", { proposalId });
        setError(String(e instanceof Error ? e.message : e));
      },
    );
  }, [proposalId, path]);

  useEffect(() => {
    setProposal(null);
    setHunks(null);
    setOwed(false);
    read();
    if (!path) return;
    const pending = onPromptChangeProposalsChanged((payload) => {
      if (payload.artifactId === path) read();
    });
    return () => {
      seq.current += 1;
      void pending.then((un) => un()).catch(() => {});
    };
  }, [read, path]);

  const states = proposal?.ledger ?? [];
  const firstOpen = hunks ? hunks.hunks.findIndex((h) => isUndecided(states.find((r) => r.id === h.id)?.state ?? "pending")) : -1;
  const current = firstOpen === -1 ? 0 : firstOpen;
  const hunkId = hunks?.hunks[current]?.id ?? null;

  const settle = (outcome: PromptDecisionOutcome, how: "accepted" | "rejected") => {
    if (!path) return;
    notePromptProposalChanged({ artifactId: path, proposal: outcome.proposal });
    setProposal(outcome.proposal);
    logInfo(["frontend"], "reconcile hunk decided", { proposalId: outcome.proposal.id, how, resolved: outcome.resolved });
    // PCR-FR-14: only the resolving decision carries a comment, so only it dispatches.
    if (outcome.resolved) {
      void dispatchDecision(outcome.proposal, outcome, undefined, agents, "").catch(() =>
        logWarn(["ai", "frontend"], "could not tell the agents what was decided", { proposalId: outcome.proposal.id }),
      );
    }
    read();
  };

  // RCT-FR-VAAP / PCR-FR-15: a decided hunk, or an accept whose comment is owed, takes no second decision.
  const undecided = firstOpen !== -1;
  const decidable = proposalId !== null && hunkId !== null && undecided && !owed && !busy;

  const accept = async () => {
    if (!decidable || !proposalId || !hunkId) return;
    setBusy(true);
    try {
      const fileName = path?.split("/").pop() ?? "";
      // RCT-FR-CLEH, PCR-FR-FGZQ: at the place that the destination line shows.
      const written = await acceptAtDestination({ proposalId, fileName, count: 1 }, (destination) =>
        api.acceptPromptChangeHunk(proposalId, hunkId, undefined, undefined, destination),
      );
      if (written === WRITE_CANCELLED) return;
      settle(written, "accepted");
      showFactoryDone("HLD edit accepted");
    } catch (e) {
      if (String(e).includes(PROMPT_PROPOSAL_ERRORS.acceptanceIncomplete)) {
        // PCR-FR-15: not a refusal. The change is applied and the conversation is owed.
        setOwed(true);
        read();
      } else {
        logWarn(["frontend"], "reconcile hunk accept refused", { proposalId });
        showFactoryRefusal("HLD edit not accepted", e);
      }
    } finally {
      setBusy(false);
    }
  };

  const reject = async () => {
    if (!decidable || !proposalId || !hunkId) return;
    setBusy(true);
    try {
      settle(await api.rejectPromptChangeHunk(proposalId, hunkId), "rejected");
      showFactoryDone("HLD edit rejected");
    } catch (e) {
      logWarn(["frontend"], "reconcile hunk reject refused", { proposalId });
      showFactoryRefusal("HLD edit not rejected", e);
    } finally {
      setBusy(false);
    }
  };

  // PCR-FR-15: the retry completes the decision; it is never a second accept.
  const retryOwed = async () => {
    if (!proposalId) return;
    setBusy(true);
    try {
      settle(await api.completePromptChangeDecision(proposalId), "accepted");
      setOwed(false);
    } catch (e) {
      showFactoryRefusal("The decision is not complete", e);
    } finally {
      setBusy(false);
    }
  };

  return { proposal, hunks, file, error, current, undecided, busy, owed, accept, reject, retryOwed };
}
