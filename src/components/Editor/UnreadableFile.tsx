/**
 * `EDT-editor.md` EDT-FR-BBJK / `DFV-diff-viewer.md` DFV-FR-RPUD: the
 * **unreadable state** of a tab whose first read of its file failed.
 *
 * It stands where the editing surface (or the comparison) would stand, so the
 * author cannot type into a document that holds nothing of the file. It says
 * that the file could not be read, gives the reason, and offers a Retry that
 * reads the file again.
 */
import { LoadFailureLine } from "../LoadFailureLine";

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
