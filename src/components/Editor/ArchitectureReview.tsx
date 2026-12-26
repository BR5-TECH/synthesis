/**
 * CAD-FR-EZPB: the review of a proposal in the Diagram view of an Architecture
 * tab (`../../../specifications/ui/CAD-calm-architecture-diagrams.md`).
 *
 * An Architecture file is one CALM diagram with no fence (PCP-FR-BPII), so its
 * one kind of change is a diagram hunk that replaces the whole file. The view
 * draws the proposed diagram as a diagram hunk is drawn in a document
 * (DCR-FR-JKVA, DCR-FR-XNPE): on `--diff-add-bg` behind a rail of `--ok`, with
 * the action chip and its Compare button (DCR-FR-HBTM). The review bar stands
 * at the foot of the column, as for every review (DCR-FR-11).
 */
import { useEffect, useMemo, useRef } from "react";

import { logDebug } from "../../logging";
import { HUNK_ATTR, HUNK_CLASS, hunkLabel, type DecoratedHunk } from "../DraftDiscussion";
import { kindWords, mountHunkDiagram } from "../DraftDiscussion/diagramHunkDecorations";
import { HUNK_KIND_ATTR } from "../ChangeRuler/measure";
import { ArchitectureDiagramView } from "./ArchitectureView";
import { ReviewOverlay } from "./ReviewOverlay";
import type { EditorReview } from "./props";

/** The diagram hunks that the view draws: every one still to decide. */
export function placeOnArchitecture(review: EditorReview): DecoratedHunk[] {
  return review.hunks
    .filter((h) => h.diagram && h.state !== "accepted" && h.state !== "withdrawn")
    .map((h) => ({
      id: h.id,
      kind: h.kind,
      state: h.state,
      from: 0,
      to: 0,
      lost: h.lost,
      position: h.position,
      total: h.total,
      agent: h.agent,
      editable: false,
      diagram: h.diagram,
      side: h.side,
      title: h.title,
    }));
}

/** The classes of the state of a hunk (DCR-FR-07). */
function stateClasses(hunk: DecoratedHunk): string[] {
  const out: string[] = [];
  if (hunk.state === "discussing") out.push(`${HUNK_CLASS}--discussing`);
  if (hunk.state === "rejected") out.push(`${HUNK_CLASS}--rejected`);
  if (hunk.lost) out.push(`${HUNK_CLASS}--lost`);
  return out;
}

/** DCR-FR-XNPE, DCR-FR-APBE: the shown diagram, drawn by the render of a diagram hunk. */
function HunkFigure({ hunk }: { hunk: DecoratedHunk }) {
  const ref = useRef<HTMLDivElement>(null);
  const { side, diagram } = hunk;
  useEffect(() => {
    const host = ref.current;
    if (!host) return;
    return mountHunkDiagram(host, hunk);
    // The rest of the hunk changes nothing in the drawing.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [side, diagram?.newSource, diagram?.oldSource]);
  return <div ref={ref} className={`${HUNK_CLASS}__diagram`} />;
}

/** DCR-FR-JKVA: the block of one hunk, which the chip finds by its id. */
function HunkBlock({
  hunk,
  focused,
  sourceText,
  onShowSource,
}: {
  hunk: DecoratedHunk;
  focused: boolean;
  sourceText: string;
  onShowSource: (line?: number) => void;
}) {
  const label = hunkLabel(hunk);
  if (hunk.state === "rejected") {
    // DCR-FR-XNPE: a rejected hunk shows no new diagram. The current diagram
    // stays, in the held tone, with the words of the mark under it.
    return (
      <>
        <div className={[HUNK_CLASS, `${HUNK_CLASS}--diagram-marked`, ...stateClasses(hunk)].join(" ")}>
          <ArchitectureDiagramView sourceText={sourceText} onShowSource={onShowSource} />
        </div>
        <div
          className={[HUNK_CLASS, `${HUNK_CLASS}--del-foot`, `${HUNK_CLASS}--diagram-foot`, ...stateClasses(hunk)].join(" ")}
          role="group"
          aria-label={label}
          data-focused={String(focused)}
          {...{ [HUNK_ATTR]: hunk.id }}
        >
          <span className={`${HUNK_CLASS}__foot-mark`} aria-hidden="true">
            !
          </span>
          <span className={`${HUNK_CLASS}__foot-words t-ui-xs`}>Diagram edit rejected</span>
        </div>
      </>
    );
  }
  return (
    <div
      className={[
        HUNK_CLASS,
        `${HUNK_CLASS}--add`,
        `${HUNK_CLASS}--diagram`,
        ...(hunk.kind === "replace" ? [`${HUNK_CLASS}--diagram-change`] : []),
        ...stateClasses(hunk),
      ].join(" ")}
      role="group"
      aria-label={label}
      data-focused={String(focused)}
      {...{ [HUNK_ATTR]: hunk.id, [HUNK_KIND_ATTR]: hunk.kind }}
    >
      <span className={`${HUNK_CLASS}__gutter`} aria-hidden="true">
        +
      </span>
      <span className={`${HUNK_CLASS}__tag t-ui-xs`} aria-hidden="true">
        {kindWords(hunk)}
      </span>
      <div className={`${HUNK_CLASS}__body`}>
        <HunkFigure hunk={hunk} />
      </div>
    </div>
  );
}

export function ArchitectureReview({
  sourceText,
  review,
  onShowSource,
}: {
  sourceText: string;
  review: EditorReview;
  /** CAD-FR-OZST: the Show source control of a diagram that does not read. */
  onShowSource: (line?: number) => void;
}) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const placed = useMemo(() => placeOnArchitecture(review), [review]);
  const focused = placed.find((h) => h.id === review.focused) ?? null;

  // DCR-FR-31: what the view could draw, told to whoever states it.
  const placedIds = placed.map((h) => h.id).join("\u0000");
  useEffect(() => {
    review.onPlaced(placedIds === "" ? [] : placedIds.split("\u0000"));
    logDebug(["frontend"], "the Architecture view shows a review", {
      hunks: placed.length,
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [placedIds]);

  return (
    <div
      ref={hostRef}
      className="architecture-review"
      data-testid="architecture-review"
      onMouseDown={(event) => {
        // DCR-FR-12: a press on a change puts it under review.
        const el = (event.target as Element | null)?.closest?.(`[${HUNK_ATTR}]`);
        const id = el?.getAttribute(HUNK_ATTR);
        if (id && id !== review.focused) review.onFocus(id);
      }}
    >
      {placed.map((hunk) => (
        <HunkBlock
          key={hunk.id}
          hunk={hunk}
          focused={hunk.id === review.focused}
          sourceText={sourceText}
          onShowSource={onShowSource}
        />
      ))}
      <ReviewOverlay review={review} focused={focused} hostRef={hostRef} />
    </div>
  );
}
