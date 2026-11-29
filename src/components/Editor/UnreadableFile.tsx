/**
 * `EDT-editor.md` EDT-FR-BBJK / `DFV-diff-viewer.md` DFV-FR-RPUD: the
 * **unreadable state** of a tab whose first read of its file failed.
 *
 * It stands where the editing surface (or the comparison) would stand, so the
 * author cannot type into a document that holds nothing of the file. It says
 * that the file could not be read, gives the reason, and offers a Retry that
 * reads the file again.
 */
import { useEffect, useRef, type RefObject } from "react";

import { LoadFailureLine } from "../LoadFailureLine";

/**
 * EDT-FR-BBJK: after a Retry made from the keyboard reads the file, the focus
 * goes to the editing surface that takes the place of the panel. Without this
 * the focus goes to the first control near the panel, which can be the page
 * width ruler, and the next arrow key then changes a setting the author did
 * not choose.
 *
 * Returns the Retry handler to give to `UnreadableFile`.
 */
export function useFocusAfterRetry(
  unreadable: boolean,
  rootRef: RefObject<HTMLElement | null>,
  retry: () => void,
): () => void {
  const pending = useRef(false);
  useEffect(() => {
    if (unreadable || !pending.current) return;
    pending.current = false;
    // One frame later, so the surface is editable when it takes the focus.
    const frame = requestAnimationFrame(() => {
      // The rich surface first: in the rich mode a textarea of the
      // frontmatter comes before it in the document order.
      const root = rootRef.current;
      const surface =
        root?.querySelector<HTMLElement>('[contenteditable="true"]') ??
        root?.querySelector<HTMLElement>("textarea");
      surface?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [unreadable, rootRef]);
  return () => {
    const active = document.activeElement;
    pending.current = active?.closest('[data-testid="unreadable-file"]') != null;
    retry();
  };
}

export function UnreadableFile({
  reason,
  onRetry,
}: {
  /** The typed reason the read gave, or null where it gave none. */
  reason: string | null;
  onRetry: () => void;
}) {
  const line = reason
    ? `This file could not be read: ${reason}. Nothing was changed on disk.`
    : "This file could not be read. Nothing was changed on disk.";
  return (
    <div style={{ padding: "16px 20px" }} data-testid="unreadable-file">
      <LoadFailureLine line={line} onRetry={onRetry} testId="unreadable-file-line" />
    </div>
  );
}
