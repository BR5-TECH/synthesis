/**
 * The viewer of the new diagram of a diagram hunk (`EDT-editor.md` EDT-FR-QWNB;
 * `DCR-draft-change-review.md` DCR-FR-TLXH).
 *
 * The viewer overlay of a fence, drawn for a source that a review gives it. It
 * has no fence to follow, so the review closes it and gives it the new source
 * when the hunk changes (DCR-FR-GAFN). It decides nothing, so it holds no
 * Accept and no Reject. Opening, zooming, panning, and closing it are view
 * state (DCR-FR-UKMP).
 */
import { useEffect } from "react";

import { logDebug } from "../../logging";
import { CalmViewerView } from "./CalmViewer";
import { MermaidViewerView } from "./DiagramViewer";
import { closeComparison, type ComparisonRequest } from "./store";
import { useComparisonFocusReturn } from "./useComparisonFocusReturn";

export function ProposedViewerOverlay({ request }: { request: ComparisonRequest }) {
  const { kind, newSource } = request.content;
  useComparisonFocusReturn(request);

  // DCR-FR-TLXH: an update that leaves the hunk without a new diagram ends the
  // viewer, as the review would have closed it on a decision.
  useEffect(() => {
    if (newSource !== null) return;
    logDebug(["frontend"], "the viewer of the proposed diagram has no diagram");
    closeComparison("hunk-decided");
  }, [newSource]);

  if (newSource === null) return null;
  return kind === "calm" ? (
    <CalmViewerView source={newSource} onClose={(reason) => closeComparison(reason)} />
  ) : (
    <MermaidViewerView source={newSource} onClose={(reason) => closeComparison(reason)} />
  );
}
