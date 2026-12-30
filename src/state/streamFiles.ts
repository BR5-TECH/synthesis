/**
 * Open the file of a stream in its own tab (`EDR-edit-redirect.md` EDR-FR-HVLA,
 * `PCR-prompt-change-review.md` PCR-FR-ZSVJ). The shell owns the tabs, and
 * registers how.
 */
import { logWarn } from "../logging";
import type { LandedAt } from "../types";

export interface StreamFile {
  path: string;
  streamId: string;
  /** The task or the stream, for the label of the tab. */
  name: string;
  branch: string;
}

let opener: ((file: StreamFile) => void) | null = null;

export function setStreamFileOpener(next: ((file: StreamFile) => void) | null): void {
  opener = next;
}

/** How to open the file of an accepted edit, or null where no tab can show it. */
export function openLanded(landed: LandedAt | null | undefined, path: string): (() => void) | null {
  if (landed?.destination.kind !== "stream") return null;
  const { streamId } = landed.destination;
  return () => {
    if (opener) opener({ path, streamId, name: landed.name, branch: landed.branch ?? "" });
    else logWarn(["frontend"], "no surface can open the file of a stream", { streamId });
  };
}
