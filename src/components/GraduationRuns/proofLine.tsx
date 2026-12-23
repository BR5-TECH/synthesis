/**
 * The proof line of a run (`GRU-graduation-runs.md` GRU-FR-DRXO, GRU-FR-UZRE,
 * GRU-FR-GEAT, GRU-FR-IHCV): what became of the proof of delivery of
 * `POD-proof-of-delivery.md`, and the act that the author can take on it.
 */
import { useEffect, useRef, useState, type ReactNode } from "react";

import * as api from "../../api";
import { useProofStatus } from "../../hooks/useProofStatus";
import { logDebug, logInfo, logWarn } from "../../logging";
import { PROVING_SENTENCE, runTitle } from "../../state/graduation";
import { openProofOverlay } from "../../state/proofOverlay";
import { missingReason, proofCode, proofRefusal } from "../../state/proofText";
import type { GraduationRun, ProofStatus } from "../../types";
import { proofSize } from "../ProofViewer";
import { isDoneState } from "../../types/graduation";

/**
 * GRU-FR-GEAT: why a saved proof of the run `runId` cannot be opened, or `null`
 * where its draft holds it.
 */
function unavailableReason(status: ProofStatus, runId: string): string | null {
  if (status.runId === runId) return null;
  if (status.runId) return "A later run replaced the proof.";
  if (status.state === "not_here") return "The proof is not yet on this machine.";
  return "The draft of this run holds no proof.";
}

export function ProofLine({ run, onChanged }: { run: GraduationRun; onChanged: () => void }) {
  const proof = run.proof ?? null;
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  // A new run, or a new state of the proof, drops what the line showed for the last one.
  const key = `${run.id}|${proof?.state ?? "off"}|${proof?.draftId ?? ""}`;
  // GRU-FR-ROBY: `shownKey` is what the line shows now, and null after it is gone.
  const shownKey = useRef<string | null>(null);
  useEffect(() => {
    shownKey.current = key;
    setRefusal(null);
    setBusy(false);
    return () => {
      shownKey.current = null;
    };
  }, [key]);

  // GRU-FR-DRXO / GRU-FR-IHCV: a run that proves, or a proof step that runs, has no action.
  if (run.state === "proving" || proof?.state === "running") {
    return (
      <p className="graduation__proof" role="status" data-testid="graduation-proof">
        <span className="graduation__proof-text">{PROVING_SENTENCE}</span>
        {run.state === "proving" && <span className="t-meta"> The work is already committed.</span>}
      </p>
    );
  }
  // GRU-FR-IHCV: a run with no proof step renders no line.
  if (!proof || proof.state === "off" || proof.state === "pending") return null;

  if (proof.state === "missing") {
    if (!isDoneState(run.state)) return null;
    const again = async () => {
      setBusy(true);
      setRefusal(null);
      logInfo(["frontend"], "proof step restart asked", { runId: run.id });
      try {
        await api.restartProofStep(run.id);
        logInfo(["frontend"], "proof step restarted", { runId: run.id });
        onChanged();
      } catch (e) {
        logWarn(["frontend"], "proof step restart refused", { runId: run.id, code: proofCode(e) });
        setRefusal(proofRefusal(e));
      } finally {
        setBusy(false);
      }
    };
    // GRU-FR-UZRE: the reason in words, and Make proof again.
    return (
      <div className="graduation__proof graduation__warning" data-testid="graduation-proof">
        <span className="graduation__proof-text">Proof of delivery missing.</span>
        <span className="t-meta"> {missingReason(proof.error)}</span>
        <button type="button" className="btn btn--sm btn--ghost" disabled={busy} onClick={() => void again()}>
          Make proof again
        </button>
        {refusal && (
          <span className="graduation__proof-refusal" role="alert" data-testid="graduation-proof-refusal">
            {refusal}
          </span>
        )}
      </div>
    );
  }

  // GRU-FR-GEAT: a saved record that names no source draft renders no line.
  if (!proof.draftId) return null;

  // GRU-FR-GEAT: Open proof, where the draft holds the stored proof of this run.
  const open = async (opener: HTMLElement) => {
    setBusy(true);
    setRefusal(null);
    try {
      const read = await api.readProof(run.id);
      // GRU-FR-ROBY: the author selected another run while the page was read.
      if (shownKey.current !== key) {
        logDebug(["frontend"], "proof read after its line was gone", { runId: run.id });
        return;
      }
      openProofOverlay({
        runId: run.id,
        runName: runTitle(run) || run.id,
        html: read.html,
        size: read.size,
        opener,
      });
    } catch (e) {
      logWarn(["frontend"], "proof read refused", { runId: run.id, code: proofCode(e) });
      if (shownKey.current === key) setRefusal(proofRefusal(e));
    } finally {
      if (shownKey.current === key) setBusy(false);
    }
  };
  return (
    <SavedProofLine draftId={proof.draftId} runId={run.id} size={proof.size} refusal={refusal}>
      <button
        type="button"
        className="btn btn--sm btn--ghost"
        aria-haspopup="dialog"
        disabled={busy}
        // WebKit does not focus a clicked button, so the opener is the target.
        onClick={(e) => void open(e.currentTarget)}
      >
        Open proof
      </button>
    </SavedProofLine>
  );
}

/** GRU-FR-GEAT: the line of a saved proof, with `action` where the draft holds it. */
function SavedProofLine({
  draftId,
  runId,
  size,
  refusal,
  children: action,
}: {
  draftId: string;
  runId: string;
  size: number | null | undefined;
  refusal: string | null;
  children: ReactNode;
}) {
  const status = useProofStatus({ draftId });
  const reason = status ? unavailableReason(status, runId) : null;
  return (
    <div className="graduation__proof-block" data-testid="graduation-proof">
      <p className="graduation__proof">
        <span className="graduation__proof-text">Proof of delivery</span>
        {typeof size === "number" && <span className="t-meta"> · {proofSize(size)}</span>}
        {status && !reason && action}
        {reason && <span className="t-meta"> {reason}</span>}
        {refusal && (
          <span className="graduation__proof-refusal" role="alert" data-testid="graduation-proof-refusal">
            {refusal}
          </span>
        )}
      </p>
    </div>
  );
}
