/**
 * Everything a tab needs to carry the action control (`ACT-action-control.md`).
 *
 * The control's own state lives in the component; what lives here is the pair the
 * component cannot own — the item's discussions (ACT-FR-22) and the composer
 * state that belongs to the item rather than to the tab (ACT-FR-14). Both are
 * keyed on the target, so a tab closed and reopened on the same item finds its
 * half-written message where it left it.
 *
 * A host with a comment rail feeds the same `discussions` result to it
 * (ACT-FR-19); a host without one lets the control render the floating panel
 * (ACT-FR-20). Either way there is one read of the log per tab, not two.
 */
import {
  useDiscussions,
  type SharedConversationContext,
  type UseDiscussionsResult,
} from "./useDiscussions";
import {
  useDiscussionComposer,
  type PendingComposerAttachment,
} from "../state/discussionComposers";
import type { DiscussionTarget } from "../types";

/**
 * Where the composer's body and strip are held, when the host already has a
 * store of its own.
 *
 * The New Artifact tab keeps the draft's in the draft's session, which is
 * cleared with the project and the worktree exactly as the rest of a draft's
 * session state is; every other host has no such store and uses the module one
 * (`../state/discussionComposers`). Either satisfies ACT-FR-14 — the composer
 * belongs to the item and survives the tab — so the seam is which store, not
 * whether there is one.
 */
export interface ComposerBinding {
  body: string;
  attachments: readonly PendingComposerAttachment[];
  setBody: (body: string) => void;
  setAttachments: (attachments: PendingComposerAttachment[]) => void;
  current: () => PendingComposerAttachment[];
}

export interface DiscussionControl {
  discussions: UseDiscussionsResult;
  composer: string;
  setComposer: (text: string) => void;
}

export function useDiscussionControl(
  target: DiscussionTarget | undefined,
  enabled = true,
  composerStore?: ComposerBinding,
  shared?: SharedConversationContext,
): DiscussionControl {
  const discussions = useDiscussions(
    target,
    enabled && target !== undefined,
    shared,
  );
  const fallback = useDiscussionComposer(target);
  const { body, setBody } = composerStore ?? fallback;

  return {
    discussions,
    composer: body,
    setComposer: setBody,
  };
}
