/**
 * The fragment discussions of a task's prompt, as the tab wires them
 * (`../../../specifications/ui/DDS-task-discussion.md` DDS-FR-QMBC,
 * `NAW-new-artifact.md` NAW-FR-14). The owner is the task, and the column
 * it shows is the task's.
 */
import { useCallback, useMemo } from "react";

import { setTaskDiscussionHidden } from "../../state/taskDiscussion";
import { useOwnerFragments, type OwnerFragments } from "../../hooks/useOwnerFragments";
import type { Discussion, DiscussionTarget } from "../../types";

export type TaskFragments = OwnerFragments;

export function useTaskFragments(input: {
  taskId: string;
  /** The task-relative path of the prompt on screen. */
  path: string | null;
  /** The prompt's Markdown source, which a fragment is a range in. */
  source: string;
  discussions: readonly Discussion[];
  selectedThreadId: string | null;
  setSelectedThreadId: (id: string | null) => void;
  /** Raised so the column's caret follows a new opening composer. */
  onOpeningStarted: () => void;
}): TaskFragments {
  const { taskId } = input;
  const owner = useMemo<DiscussionTarget>(() => ({ kind: "draft", draftId: taskId }), [taskId]);
  const showColumn = useCallback(() => setTaskDiscussionHidden(taskId, false), [taskId]);
  return useOwnerFragments({ ...input, owner, showColumn });
}
