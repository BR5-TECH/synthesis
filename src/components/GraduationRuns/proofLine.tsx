/**
 * The proof line of a run (`GRU-graduation-runs.md` GRU-FR-DRXO, GRU-FR-UZRE,
 * GRU-FR-GEAT, GRU-FR-IHCV): what became of the proof of delivery of
 * `POD-proof-of-delivery.md`, and the act that the author can take on it.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logDebug, logInfo, logWarn } from "../../logging";
import { PROVING_SENTENCE, runTitle } from "../../state/graduation";
import { openProofOverlay } from "../../state/proofOverlay";
import type { GraduationRun } from "../../types";
import { proofSize } from "../ProofViewer";
import { isDoneState } from "../../types/graduation";

/** POD-FR-VSOX: why the page is missing, in words. */
export function missingReason(error: string | null | undefined): string {
  switch (error) {
    case "turn_failed":
      return "The proof turn failed.";
    case "timed_out":
      return "The proof turn reached its time limit.";
    case "launch_failed":
      return "The proof turn could not start.";
    case "proof_asked_question":
      return "The proof turn asked a question. The question is in the run log.";
    case "file_missing":
      return "The proof turn wrote no page.";
    case "not_html":
      return "The page that the proof turn wrote is not HTML.";
    default:
      return "The cause was not recorded.";
  }
}

/** The code of a refusal: a bare string, or the `code` of an error object. */
function codeOf(reason: unknown): string {
  if (typeof reason === "string") return reason;
  if (reason && typeof reason === "object" && typeof (reason as { code?: unknown }).code === "string") {
    return (reason as { code: string }).code;
  }
  return String(reason);
}

/** POD-FR-AKZX / POD-FR-PVYT: a refusal of a proof operation, in words. */
export function proofRefusal(reason: unknown): string {
  switch (codeOf(reason)) {
    case "proof_not_missing":
      return "The proof is not missing now.";
    case "proof_target_gone":
      return "The branch of the run no longer exists.";
    case "queue_busy":
      return "Another run holds the queue of this run. Try again when it ends.";
    case "proof_not_saved":
      return "The proof is not saved.";
    case "run_not_found":
      return "The run was not found.";
    default:
      return "The proof operation was refused.";
  }
}

export function ProofLine({ run, onChanged }: { run: GraduationRun; onChanged: () => void }) {
  const proof = run.proof ?? null;
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  // A new run, or a new state of the proof, drops what the line showed for the last one.
  const key = `${run.id}|${proof?.state ?? "off"}|${proof?.commit ?? ""}`;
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
        logWarn(["frontend"], "proof step restart refused", { runId: run.id, code: codeOf(e) });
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

  // GRU-FR-GEAT: the size of the page and Open proof.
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
      logWarn(["frontend"], "proof read refused", { runId: run.id, code: codeOf(e) });
      if (shownKey.current === key) setRefusal(proofRefusal(e));
    } finally {
      if (shownKey.current === key) setBusy(false);
    }
  };
  return (
    <div className="graduation__proof-block" data-testid="graduation-proof">
      <p className="graduation__proof">
        <span className="graduation__proof-text">Proof of delivery</span>
        {typeof proof.size === "number" && <span className="t-meta"> · {proofSize(proof.size)}</span>}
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
        {refusal && (
          <span className="graduation__proof-refusal" role="alert" data-testid="graduation-proof-refusal">
            {refusal}
          </span>
        )}
      </p>
    </div>
  );
}
