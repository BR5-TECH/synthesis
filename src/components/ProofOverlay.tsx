/**
 * The proof overlay of the window (`GRU-graduation-runs.md` GRU-FR-BWXD –
 * GRU-FR-ROBY), mounted only while open: the restricted proof viewer in the
 * frame of the diagram overlays. A new opening remounts it, so each opening
 * starts at the size and the place of EDT-FR-NKGX.
 */
import { useEffect, useRef } from "react";

import { closeProofOverlay, useProofOverlayRequest, type ProofOverlayRequest } from "../state/proofOverlay";
import { OverlayFrame } from "./DiagramEditor/OverlayFrame";
import { ProofViewer, proofSize } from "./ProofViewer";

export function ProofOverlayHost() {
  const request = useProofOverlayRequest();
  if (request === null) return null;
  return <ProofOverlay key={request.id} request={request} />;
}

function ProofOverlay({ request }: { request: ProofOverlayRequest }) {
  const closeRef = useRef<HTMLButtonElement>(null);
  const frameRef = useRef<HTMLIFrameElement>(null);

  // GRU-FR-WPBK: the focus starts on the Close control, where Escape works.
  useEffect(() => {
    closeRef.current?.focus();
  }, []);

  const title = `Proof of delivery · ${request.runName}`;
  // GRU-FR-WPBK: a browser moves Tab out of a frame by itself, and the window
  // sees no key of it. A stop on each side of the frame takes that focus to
  // the Close control, so it never leaves the overlay.
  const stop = <span tabIndex={0} aria-hidden="true" onFocus={() => closeRef.current?.focus()} />;
  return (
    <OverlayFrame
      label={title}
      className="proof-overlay"
      scrimTestId="proof-overlay-scrim"
      home={closeRef}
      closeRef={closeRef}
      onClose={closeProofOverlay}
      closeOnScrim
      // GRU-FR-WPBK: the page is the only other part, in both directions.
      onKeyDown={(e) => {
        if (e.key !== "Tab") return;
        e.preventDefault();
        frameRef.current?.focus();
      }}
      controls={<span className="proof-overlay__size">{proofSize(request.size)}</span>}
    >
      <div className="proof-overlay__body">
        {stop}
        <ProofViewer html={request.html} title={title} frameRef={frameRef} />
        {stop}
      </div>
    </OverlayFrame>
  );
}
