/**
 * CAD-FR-GLCQ: the drawing of a CALM diagram in a pane of the comparison
 * pop-up. It reads the source with the read of the Editor
 * (`CLM-calm-model.md` CLM-FR-ODQZ) and shows the canvas on the terms of
 * EDT-FR-JMTD: fitted in its area, and zoomed and panned by the author. A read
 * that ends with an error shows its source and its error statement (CAD-FR-ITUS).
 */
import { useMemo, useRef } from "react";

import { NO_NODES_STATEMENT } from "../../calm/types";
import { CALM_DIAGRAM_LABEL } from "../CalmDiagram/labels";
import { CalmCanvas } from "../CalmDiagram/CalmCanvas";
import { useCalmRead, type RenderedCalm } from "../CalmDiagram/useCalmRead";
import { Icon } from "../icons";
import { NO_DIAGRAM } from "./DiagramPreview";
import { usePanZoom } from "./usePanZoom";

/** The failed state of a pane: the error and the source, both as text. */
export function PaneFailure({
  summary,
  detail,
  source,
  label,
}: {
  summary: string;
  detail?: string;
  source: string;
  label: string;
}) {
  return (
    <div className="diagram-comparison__failed doc">
      <div className="mermaid-error diagram-editor__error" role="alert">
        <span className="mermaid-error__summary">Diagram error: {summary}</span>
        {detail !== undefined && <span className="mermaid-error__detail">{detail}</span>}
      </div>
      <pre className="diagram-comparison__source" aria-label={`${label} source`}>
        {source}
      </pre>
    </div>
  );
}

export function CalmPaneDiagram({ source, label }: { source: string; label: string }) {
  // EDT-FR-JMTD: while a read is in progress, the pane keeps what it shows.
  const { empty, settled, lastRendered } = useCalmRead(source);
  const failed = !empty && settled?.state === "error" ? settled : null;
  if (failed !== null) {
    return (
      <PaneFailure summary={failed.summary} detail={failed.detail} source={source} label={label} />
    );
  }
  if (empty) return <p className="diagram-comparison__empty">{NO_DIAGRAM}</p>;
  const shown = settled?.state === "rendered" ? settled : lastRendered;
  if (shown === null) {
    return (
      <p className="diagram-comparison__empty" role="status">
        Rendering diagram…
      </p>
    );
  }
  if (shown.layout.graph.nodes.length === 0) {
    return <p className="diagram-comparison__empty">{NO_NODES_STATEMENT}</p>;
  }
  return <CalmPaneFigure shown={shown} label={label} />;
}

function CalmPaneFigure({ shown, label }: { shown: RenderedCalm; label: string }) {
  const areaRef = useRef<HTMLDivElement>(null);
  const { layout } = shown;
  const natural = useMemo(
    () => ({ width: layout.width, height: layout.height }),
    [layout.width, layout.height],
  );
  const { transform, dragging, fit, onKeyDown, onPointerDown } = usePanZoom(
    areaRef,
    natural,
    shown.tag,
  );
  return (
    <>
      <div className="diagram-comparison__tools">
        <span className="diagram-viewer__zoom">{Math.round(transform.scale * 100)}%</span>
        <button
          type="button"
          className="btn btn--ghost btn--sm diagram-viewer__fit"
          aria-label={`Fit ${label.toLowerCase()} to its pane`}
          title="Fit to pane"
          onClick={fit}
        >
          <Icon.Fit size={12} />
          <span>Fit</span>
        </button>
      </div>
      <div
        ref={areaRef}
        className={`diagram-viewer__area diagram-comparison__area doc${dragging ? " diagram-viewer__area--dragging" : ""}`}
        role="img"
        aria-label={CALM_DIAGRAM_LABEL}
        tabIndex={0}
        onPointerDown={onPointerDown}
        onKeyDown={onKeyDown}
      >
        <div
          className="diagram-viewer__stage"
          style={{
            width: layout.width,
            height: layout.height,
            transform: `translate(${transform.x}px, ${transform.y}px) scale(${transform.scale})`,
          }}
        >
          <CalmCanvas layout={layout} />
        </div>
      </div>
    </>
  );
}
