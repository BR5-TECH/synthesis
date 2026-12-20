/**
 * The diagram viewer overlay (`EDT-editor.md` EDT-FR-KMSI – EDT-FR-EAOC).
 *
 * The frame, the geometry, and the focus trap are the ones of the diagram
 * editor overlay (`OverlayFrame`). The content is the diagram of the fence
 * alone, which the author zooms and pans. Zoom and pan are view state of this
 * opening: they change no byte of the buffer (EDT-FR-EAOC) and the next
 * opening starts fitted again (EDT-FR-JJDP).
 *
 * The drawing and the controls are `MermaidViewerView`, which takes a source.
 * The fence viewer gives it the source of the fence it follows. A review gives
 * it the new diagram of a diagram hunk (EDT-FR-QWNB).
 */
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";

import { logDebug, logWarn } from "../../logging";
import { Icon } from "../icons";
import { diagramElement } from "../markdownMermaidRender";
import { PaneFailure } from "./ComparisonCalm";
import { NO_DIAGRAM } from "./DiagramPreview";
import { OverlayFrame } from "./OverlayFrame";
import type { DiagramEditorRequest } from "./store";
import { useDiagramRender, type RenderedDiagram } from "./useDiagramRender";
import { useFence } from "./useFence";
import { sameSize, usePanZoom } from "./usePanZoom";
import { naturalSize, type Size } from "./viewerGeometry";

/** EDT-FR-CCZU: the accessible names of the viewer and its controls. */
export const DIAGRAM_VIEWER_LABEL = "View Mermaid diagram";
export const FIT_LABEL = "Fit to window";
/** EDT-FR-VWNJ: the accessible name of the diagram area. */
export const VIEWER_DIAGRAM_LABEL = "Mermaid diagram";

export function DiagramViewerOverlay({ request }: { request: DiagramEditorRequest }) {
  const shownSource = useRef<string | null>(null);
  const { source, finish } = useFence(request, () => shownSource.current);
  shownSource.current = source;
  return (
    <MermaidViewerView
      source={source}
      onClose={finish}
      // EDT-FR-JRDD: a source that stops being a valid diagram closes the viewer.
      onInvalid={() => finish("not-a-diagram")}
    />
  );
}

/**
 * The viewer of one Mermaid source. `onInvalid` is called when the source stops
 * being a valid diagram (EDT-FR-JRDD). Without it, the viewer stays open and
 * shows the source and the error message (EDT-FR-QWNB).
 */
export function MermaidViewerView({
  source,
  onClose,
  onInvalid,
  controls,
}: {
  source: string;
  onClose: (reason: "close" | "escape") => void;
  onInvalid?: () => void;
  /** More controls of the title bar, before the zoom readout. */
  controls?: ReactNode;
}) {
  const areaRef = useRef<HTMLDivElement>(null);
  const failureRef = useRef<HTMLDivElement>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const { empty, settled, lastRendered } = useDiagramRender(source);

  // EDT-FR-JRDD: a source that stops being a valid diagram closes the viewer.
  // A render in progress is not an error: the viewer keeps what it shows.
  const invalid = empty || settled?.state === "error";
  const invalidRef = useRef(onInvalid);
  invalidRef.current = onInvalid;
  useEffect(() => {
    if (!invalid || !invalidRef.current) return;
    logDebug(["frontend"], "the diagram viewer has no valid diagram", { empty });
    invalidRef.current();
  }, [invalid, empty]);
  const failed = onInvalid === undefined && invalid;

  // EDT-FR-LVFQ: the diagram that shows. While a changed source renders, the
  // last diagram of this opening stays.
  const shown: RenderedDiagram | null =
    settled?.state === "rendered" ? settled : invalid ? null : lastRendered;

  const [natural, setNatural] = useState<Size | null>(null);

  // EDT-FR-VWNJ: the drawing of the fence, with its natural size, so the
  // transform alone sets the size on screen.
  useLayoutEffect(() => {
    const stage = stageRef.current;
    if (!stage) return;
    const node = shown ? diagramElement(shown.svg, shown.id) : null;
    let size: Size | null = null;
    if (node) {
      size = naturalSize(node);
      if (size) {
        node.setAttribute("width", String(size.width));
        node.setAttribute("height", String(size.height));
      }
      (node as SVGElement).style.removeProperty("max-width");
      if (!size) logWarn(["frontend"], "the diagram viewer cannot find the size of the diagram");
    }
    stage.replaceChildren(...(node ? [node] : []));
    setNatural((last) => (sameSize(last, size) ? last : size));
  }, [shown]);

  const { transform, fitted, dragging, fit, onKeyDown, onPointerDown } = usePanZoom(
    areaRef,
    natural,
    shown,
  );

  // EDT-FR-ELUJ: focus moves into the diagram area.
  useEffect(() => {
    (failed ? failureRef : areaRef).current?.focus();
  }, [failed]);

  return (
    <OverlayFrame
      label={DIAGRAM_VIEWER_LABEL}
      className="diagram-viewer"
      scrimTestId="diagram-viewer-scrim"
      home={failed ? failureRef : areaRef}
      onClose={onClose}
      // The failure view keeps its arrow keys for scrolling its text.
      onKeyDown={failed ? undefined : onKeyDown}
      controls={
        <>
          {controls}
          <span className="diagram-viewer__zoom" data-testid="diagram-viewer-zoom">
            {Math.round(transform.scale * 100)}%
          </span>
          <button
            type="button"
            className="btn btn--ghost btn--sm diagram-viewer__fit"
            aria-label={FIT_LABEL}
            title={FIT_LABEL}
            onClick={fit}
          >
            <Icon.Fit size={12} />
            <span>Fit</span>
          </button>
        </>
      }
    >
      {failed && (
        // EDT-FR-QWNB: the source and the message, both as text.
        <div ref={failureRef} className="diagram-viewer__failure" tabIndex={0}>
          {settled?.state === "error" ? (
            <PaneFailure
              summary={settled.summary}
              detail={settled.detail}
              source={source}
              label={VIEWER_DIAGRAM_LABEL}
            />
          ) : (
            <p className="diagram-comparison__empty">{NO_DIAGRAM}</p>
          )}
        </div>
      )}
      {/* The area stays mounted while the failure shows, hidden, so the fit,
          the measure, and the wheel of the pan and zoom stay bound to it. */}
      <div
        ref={areaRef}
        className={`diagram-viewer__area doc${dragging ? " diagram-viewer__area--dragging" : ""}`}
        role="img"
        aria-label={VIEWER_DIAGRAM_LABEL}
        tabIndex={failed ? -1 : 0}
        hidden={failed}
        data-fitted={fitted ? "true" : undefined}
        onPointerDown={onPointerDown}
        // EDT-FR-JBZU: a link in a diagram does nothing here either.
        onClick={(event) => event.preventDefault()}
      >
        <div
          ref={stageRef}
          className="mermaid-diagram diagram-viewer__stage"
          data-testid="diagram-viewer-stage"
          style={{
            transform: `translate(${transform.x}px, ${transform.y}px) scale(${transform.scale})`,
          }}
        />
      </div>
    </OverlayFrame>
  );
}
