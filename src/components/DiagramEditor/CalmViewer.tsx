/**
 * CAD-FR-LLNQ – CAD-FR-NNHM: the diagram viewer overlay on a CALM fence. Its
 * frame, focus trap, and closing are the ones of the Mermaid viewer
 * (`EDT-editor.md` EDT-FR-KMSI – EDT-FR-EAOC). Its content is the interactive
 * CALM canvas with the flow selector and the details panel.
 */
import { useEffect, useRef } from "react";

import { logDebug } from "../../logging";
import {
  CalmFlowSelect,
  CalmStage,
  CalmZoomControls,
  useCalmInteraction,
} from "../CalmDiagram/CalmInteractive";
import { useCalmRead, type RenderedCalm } from "../CalmDiagram/useCalmRead";
import type { CalmLayout } from "../../calm/types";
import { PaneFailure } from "./ComparisonCalm";
import { NO_DIAGRAM } from "./DiagramPreview";
import { LegendToggle } from "./LegendToggle";
import { OverlayFrame } from "./OverlayFrame";
import type { DiagramEditorRequest } from "./store";
import { useFence } from "./useFence";

/** CAD-FR-LLNQ: the accessible name of the viewer on a CALM fence. */
export const CALM_VIEWER_LABEL = "View CALM architecture";

export function CalmViewerOverlay({ request }: { request: DiagramEditorRequest }) {
  const shownSource = useRef<string | null>(null);
  const { source, finish } = useFence(request, () => shownSource.current);
  shownSource.current = source;
  return (
    <CalmViewerView
      source={source}
      onClose={finish}
      // EDT-FR-JRDD: a source that stops being a valid diagram closes the viewer.
      onInvalid={() => finish("not-a-diagram")}
    />
  );
}

/**
 * The viewer of one CALM source. `onInvalid` is called when the source stops
 * being a valid diagram (EDT-FR-JRDD). Without it, the viewer stays open and
 * shows the source and the error statement (EDT-FR-QWNB).
 */
export function CalmViewerView({
  source,
  onClose,
  onInvalid,
}: {
  source: string;
  onClose: (reason: "close" | "escape") => void;
  onInvalid?: () => void;
}) {
  const waitingRef = useRef<HTMLParagraphElement>(null);
  const failureRef = useRef<HTMLDivElement>(null);
  const { empty, settled, lastRendered } = useCalmRead(source);

  // EDT-FR-JRDD: a source that stops being a valid diagram closes the viewer.
  const invalid = empty || settled?.state === "error";
  const invalidRef = useRef(onInvalid);
  invalidRef.current = onInvalid;
  useEffect(() => {
    if (!invalid || !invalidRef.current) return;
    logDebug(["frontend"], "the CALM viewer has no valid diagram", { empty });
    invalidRef.current();
  }, [invalid, empty]);
  const failed = onInvalid === undefined && invalid;
  useEffect(() => {
    if (failed) failureRef.current?.focus();
  }, [failed]);

  // EDT-FR-LVFQ: while a changed source reads, the last diagram stays.
  const shown: RenderedCalm | null =
    settled?.state === "rendered" ? settled : invalid ? null : lastRendered;
  if (failed) {
    // EDT-FR-QWNB: the source and the statement, both as text.
    return (
      <OverlayFrame
        label={CALM_VIEWER_LABEL}
        className="diagram-viewer calm-viewer"
        scrimTestId="diagram-viewer-scrim"
        home={failureRef}
        onClose={onClose}
      >
        <div ref={failureRef} className="diagram-viewer__failure" tabIndex={0}>
          {settled?.state === "error" ? (
            <PaneFailure
              summary={settled.summary}
              detail={settled.detail}
              source={source}
              label={CALM_VIEWER_LABEL}
            />
          ) : (
            <p className="diagram-comparison__empty">{NO_DIAGRAM}</p>
          )}
        </div>
      </OverlayFrame>
    );
  }
  if (!shown) {
    return (
      <OverlayFrame
        label={CALM_VIEWER_LABEL}
        className="diagram-viewer calm-viewer"
        scrimTestId="diagram-viewer-scrim"
        home={waitingRef}
        onClose={onClose}
      >
        <p ref={waitingRef} className="diagram-editor__statement" tabIndex={-1}>
          Reading the architecture…
        </p>
      </OverlayFrame>
    );
  }
  return <CalmViewerBody layout={shown.layout} finish={onClose} />;
}

function CalmViewerBody({
  layout,
  finish,
}: {
  layout: CalmLayout;
  finish: (reason: "close" | "escape") => void;
}) {
  const ix = useCalmInteraction(layout);

  // EDT-FR-ELUJ: focus moves into the diagram area.
  useEffect(() => {
    ix.areaRef.current?.focus();
  }, [ix.areaRef]);

  return (
    <OverlayFrame
      label={CALM_VIEWER_LABEL}
      className="diagram-viewer calm-viewer"
      scrimTestId="diagram-viewer-scrim"
      home={ix.areaRef}
      selectable=".calm-details"
      onClose={finish}
      controls={
        <>
          <CalmFlowSelect ix={ix} />
          <CalmZoomControls ix={ix} />
          {/* CAD-FR-RLDM: after the Fit control, before the Close control. */}
          <LegendToggle legend="details" />
        </>
      }
    >
      <CalmStage ix={ix} />
    </OverlayFrame>
  );
}
