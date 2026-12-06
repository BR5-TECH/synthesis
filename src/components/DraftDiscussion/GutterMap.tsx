/**
 * DCR-FR-BQNL: the gutter map, which is the change ruler of
 * `../../../specifications/ui/CRL-change-ruler.md` in control form.
 *
 * It stands right of the document scroller's scrollbar and does not scroll
 * (CRL-FR-AYPU). One mark per change, placed where the change is drawn, so a
 * change outside the viewport stays visible as a mark. Put it in the same flex
 * row as the scroller.
 */
import { useMemo } from "react";

import { ChangeRuler, collectHunkElements, type ChangeKind, type RulerControl } from "../ChangeRuler";
import type { HunkKind } from "../../types";
import { HUNK_ATTR } from "./hunkConstants";
import { hunkLabel, type DecoratedHunk } from "./hunkDecorations";

/** DCR-FR-BQNL: an insertion is added, a deletion removed, a replace changed. */
const RULER_KIND: Record<HunkKind, ChangeKind> = { add: "add", del: "del", replace: "mod" };

export function GutterMap({
  hunks,
  focused,
  extent,
  onSelect,
  getScroller = () => null,
  enabled = true,
}: {
  hunks: readonly DecoratedHunk[];
  focused: string | null;
  /**
   * The size of the document the hunks' offsets are within. A hunk the
   * surface draws no element for is placed by its offset in it.
   */
  extent: number;
  onSelect: (hunkId: string) => void;
  /** The document scroller the map stands beside. */
  getScroller?: () => HTMLElement | null;
  /** False while the surface the map is for is not showing. */
  enabled?: boolean;
}) {
  const kinds = useMemo(
    () => new Map(hunks.map((hunk) => [hunk.id, RULER_KIND[hunk.kind]] as const)),
    [hunks],
  );
  const controls: RulerControl[] = useMemo(
    () =>
      hunks.map((hunk) => ({
        id: hunk.id,
        kind: RULER_KIND[hunk.kind],
        // DCR-FR-28: a real control with a name, not a coloured span. The
        // accelerators are the primary way between the changes, but a mark
        // that can only be clicked is a route a keyboard cannot take at all.
        label: hunkLabel(hunk),
        focused: hunk.id === focused,
        lost: hunk.lost,
        fallback: extent > 0 ? hunk.from / extent : 0,
      })),
    [hunks, focused, extent],
  );
  return (
    <ChangeRuler
      getScroller={getScroller}
      collect={(scroller) => collectHunkElements(scroller, HUNK_ATTR, kinds)}
      // A new array of the same hunks is not a reason to set the ruler up again.
      watch={[...kinds].map(([id, kind]) => `${id}:${kind}`).join(",")}
      enabled={enabled && hunks.length > 0}
      controls={controls}
      onSelect={onSelect}
      label="Proposed edits in this document"
      testId="hunk-gutter-map"
    />
  );
}
