/**
 * What a review draws **over** the document rather than in it
 * (`../../../specifications/ui/DCR-draft-change-review.md` DCR-FR-12).
 *
 * The changes themselves are decorations, which ProseMirror owns. The action
 * chip is not: it is three real controls that must be focusable and
 * disableable. It lives inside the scroller, so it travels with the passage it
 * is about instead of hanging in one place while it scrolls away. The gutter
 * map (DCR-FR-BQNL) stands outside the scroller, beside it.
 */
import { HunkChip, useScrollToHunk } from "../DraftDiscussion";
import { StepAsk } from "../DraftDiscussion/StepAsk";
import { isUndecided } from "../../types";
import type { DecoratedHunk } from "../DraftDiscussion";
import type { EditorReview } from "./props";

export function ReviewOverlay({
  review,
  focused,
  hostRef,
  drawsDiagrams = true,
}: {
  /** Absent while the draft holds no undecided proposal, which draws nothing. */
  review: EditorReview | undefined;
  /** The change under review, if the document could place it. */
  focused: DecoratedHunk | null;
  hostRef: React.RefObject<HTMLDivElement | null>;
  /** False on the source surface, which shows the text of a diagram. */
  drawsDiagrams?: boolean;
}) {
  // DCR-FR-30: the document follows the review. Called before the early return
  // so the hook order does not change with the presence of a proposal.
  useScrollToHunk(
    hostRef,
    review?.proposalId ?? null,
    review?.focused ?? null,
    review?.reveal ?? 0,
  );
  if (!review) return null;
  const { onAskStep, onShowSide } = review;
  return (
    <>
      {/* DCR-FR-JGBZ: a step of a drawn diagram, for an undecided change. */}
      {onAskStep && (
        <StepAsk
          hostRef={hostRef}
          agentOf={(hunkId) => {
            const hunk = review.hunks.find((h) => h.id === hunkId);
            return hunk && isUndecided(hunk.state) ? (review.askName ?? hunk.agent) : null;
          }}
          onOpen={(hunkId) => {
            if (hunkId !== review.focused) review.onFocus(hunkId);
          }}
          onAsk={onAskStep}
        />
      )}
      {focused && (
        <HunkChip
          hunk={focused}
          hostRef={hostRef}
          busy={review.busy}
          onAccept={() => review.onAccept(focused.id)}
          onReject={() => review.onReject(focused.id)}
          onDiscuss={() => review.onDiscuss(focused.id)}
          // HLE-FR-BUSC: the plan items that cite the feature the hunk changes.
          note={review.chipNote?.(focused.id) ?? null}
          // DCR-FR-ESIY, DCR-FR-UKMP: the document column takes the focus back
          // where the Compare button is gone when the pop-up closes.
          onCompare={
            review.onCompare
              ? (opener) => review.onCompare?.(focused.id, opener, hostRef.current)
              : undefined
          }
          // DCR-FR-TLXH: the viewer of the new diagram, on the same terms.
          onZoom={
            review.onZoom
              ? (opener) => review.onZoom?.(focused.id, opener, hostRef.current)
              : undefined
          }
          // DCR-FR-APBE: only where the surface draws the diagram.
          onShowSide={
            drawsDiagrams && onShowSide ? (side) => onShowSide(focused.id, side) : undefined
          }
        />
      )}
    </>
  );
}
