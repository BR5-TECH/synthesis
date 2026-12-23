/**
 * The proof button of a tab (`GRU-graduation-runs.md` GRU-FR-RVPW, GRU-FR-PVLA,
 * GRU-FR-LRAK): the draft tab and the OpenSpec change tab open the stored proof
 * of delivery from it.
 */
import { useEffect, useId, useRef, useState } from "react";

import * as api from "../api";
import { proofTargetKey, useProofStatus, type ProofTarget } from "../hooks/useProofStatus";
import { logDebug, logWarn } from "../logging";
import { missingReason, proofCode, proofRefusal } from "../state/proofText";
import { openProofOverlay } from "../state/proofOverlay";
import type { ProofStatus } from "../types";

/** Why the button has no action, or `null` where it has one. */
function reasonOf(status: ProofStatus): string | null {
  switch (status.state) {
    case "making":
      return "The proof of delivery is being made.";
    case "missing":
      return `The proof of delivery is missing. ${missingReason(status.error)}`;
    case "not_here":
      return "The proof of delivery is not yet on this machine.";
    default:
      return null;
  }
}

/** GRU-FR-LRAK: what a change of state says. */
function announcementOf(status: ProofStatus): string {
  if (status.state === "saved") return "The proof of delivery is ready.";
  return reasonOf(status) ?? "There is no proof of delivery now.";
}

/** The widest a bubble of the button gets, as the stylesheet states it. */
const BUBBLE_WIDTH = 280;

export function ProofButton({ target }: { target: ProofTarget }) {
  const key = proofTargetKey(target);
  // A new target starts with no announcement and no refusal of the last one.
  return <ProofControl key={key} target={target} />;
}

function ProofControl({ target }: { target: ProofTarget }) {
  const status = useProofStatus(target);
  const descriptionId = useId();
  const [refusal, setRefusal] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState("");
  // The side that a bubble opens to, set each time one can show.
  const [align, setAlign] = useState<"start" | "end">("start");
  const place = (anchor: HTMLElement) =>
    setAlign(anchor.getBoundingClientRect().left + BUBBLE_WIDTH > window.innerWidth ? "end" : "start");
  const reading = useRef(false);
  // A new state, or a new run of the stored proof, drops the refusal of the last one.
  const version = status ? `${status.state}|${status.draftId ?? ""}|${status.runId ?? ""}` : null;

  // GRU-FR-LRAK: a change after the first read is announced once. The first read is not.
  const announced = useRef<string | null>(null);
  useEffect(() => {
    if (!status) return;
    setRefusal(null);
    const words = announcementOf(status);
    if (announced.current !== null && announced.current !== words) setAnnouncement(words);
    announced.current = words;
    // `version` holds each field that the words read, but the error of a missing page.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [version, status?.error]);

  // GRU-FR-PVLA.
  const open = async (draftId: string, opener: HTMLElement) => {
    if (reading.current) return;
    reading.current = true;
    setRefusal(null);
    try {
      const page = await api.readDraftProof(draftId);
      // GRU-FR-ROBY: the control that asked is gone.
      if (!opener.isConnected) {
        logDebug(["frontend"], "proof read after its button was gone", { draftId });
        return;
      }
      openProofOverlay({ runId: page.runId, runName: page.runName, html: page.html, size: page.size, opener });
    } catch (e) {
      logWarn(["frontend"], "proof read refused", { draftId, code: proofCode(e) });
      setRefusal(proofRefusal(e));
    } finally {
      reading.current = false;
    }
  };

  const reason = status ? reasonOf(status) : null;
  const draftId = status?.state === "saved" ? status.draftId : undefined;
  return (
    <>
      {/* The region stays in the tree, so a change of its text is announced. */}
      <span className="sr-only" aria-live="polite" data-testid="proof-announcement">
        {announcement}
      </span>
      {status && status.state !== "none" && (
        <span
          className="proof-button"
          data-align={align}
          onPointerEnter={(e) => place(e.currentTarget)}
          onFocus={(e) => place(e.currentTarget)}
        >
          <button
            type="button"
            className="btn btn--sm btn--ghost proof-button__control"
            aria-label="Proof of delivery"
            aria-haspopup="dialog"
            // Not `disabled`, so the button keeps the focus and states its reason.
            aria-disabled={draftId === undefined || undefined}
            aria-describedby={reason ? descriptionId : undefined}
            data-testid="proof-button"
            // WebKit does not focus a clicked button, so the opener is the target.
            onClick={(e) => {
              if (draftId !== undefined) void open(draftId, e.currentTarget);
            }}
          >
            {status.state === "making" ? "Making the proof" : "Proof"}
          </button>
          {reason && (
            <>
              <span className="sr-only" id={descriptionId}>
                {reason}
              </span>
              <span className="proof-button__reason" aria-hidden="true">
                {reason}
              </span>
            </>
          )}
          {refusal && (
            <span className="proof-button__refusal t-ui-xs" role="alert" data-testid="proof-button-refusal">
              {refusal}
            </span>
          )}
        </span>
      )}
    </>
  );
}
