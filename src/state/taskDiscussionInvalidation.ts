/**
 * What the application forgets when a task is deleted
 * (`../../specifications/core/CMS-comments-storage.md` CMS-FR-39,
 * `../../specifications/core/DRS-task-storage.md` DRS-FR-21).
 *
 * A task owner's discussions live exactly as long as the task does, and
 * deleting the task is the only thing that ends them. The backend removes the
 * logs and the attachments. This module is the frontend half: the discussions
 * are gone, so what is held about them — the unsent text and attachments, the
 * reading position, the outstanding turns, the focus requests, and the cached
 * conversations — goes with them. Nothing is left that could render a
 * discussion the backend no longer has, and a task that is created later
 * cannot inherit the text of one that was deleted.
 *
 * Graduating a task calls nothing here: it removes no discussion
 * (CMS-FR-39, NAW-FR-20).
 */
import { logDebug } from "../logging";
import { discussionTargetKey, discussionTaskId } from "../types";
import { forgetThreads, heldThreads } from "./conversationThreads";
import { consumePendingFocus } from "./discussionFocus";
import { clearDiscussionSession } from "./discussionSession";

/** Forget every discussion of one task, and the opening composer of the task. */
export function invalidateTaskDiscussions(taskId: string): void {
  const owned = heldThreads().filter(
    (d) =>
      discussionTaskId(d) === taskId ||
      (d.fragmentTarget?.owner.kind === "draft" &&
        d.fragmentTarget.owner.draftId === taskId),
  );
  for (const d of owned) {
    clearDiscussionSession(d.id);
    consumePendingFocus(d.id);
  }
  forgetThreads(owned.map((d) => d.id));
  // The opening composer is keyed by the target rather than by a discussion.
  clearDiscussionSession(discussionTargetKey({ kind: "draft", draftId: taskId }));
  logDebug(["frontend"], "the discussions of a deleted task were forgotten", {
    taskId,
    discussions: owned.length,
  });
}
