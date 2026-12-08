/**
 * The fragment discussions of a draft's prompt, as the tab wires them
 * (`../../../specifications/ui/DDS-draft-discussion.md` DDS-FR-QMBC,
 * `NAW-new-artifact.md` NAW-FR-14). The owner is the draft, and the column
 * it shows is the draft's.
 */
import { useCallback, useMemo } from "react";

import { setDraftDiscussionHidden } from "../../state/draftDiscussion";
import { useOwnerFragments, type OwnerFragments } from "../../hooks/useOwnerFragments";
import type { Discussion, DiscussionTarget } from "../../types";

export type DraftFragments = OwnerFragments;

export function useDraftFragments(input: {
  draftId: string;
  /** The draft-relative path of the prompt on screen. */
  path: string | null;
  /** The prompt's Markdown source, which a fragment is a range in. */
  source: string;
  discussions: readonly Discussion[];
  selectedThreadId: string | null;
  setSelectedThreadId: (id: string | null) => void;
  /** Raised so the column's caret follows a new opening composer. */
  onOpeningStarted: () => void;
}): DraftFragments {
  const { draftId } = input;
  const owner = useMemo<DiscussionTarget>(() => ({ kind: "draft", draftId }), [draftId]);
  const showColumn = useCallback(() => setDraftDiscussionHidden(draftId, false), [draftId]);
  return useOwnerFragments({ ...input, owner, showColumn });
}
