/**
 * DCP-FR-ZDSP: the decomposition event, split out of `events.ts` to keep that
 * file small. `events.ts` re-exports it.
 */

import type { UnlistenFn } from "@tauri-apps/api/event";
import { listenProject } from "./projectEvents";

import type { NewTaskProposalsChangedPayload } from "./types";

/** DCP-FR-ZDSP: a new-task proposal was recorded, updated, or decided, or a decomposition was confirmed. */
export const NEW_TASK_PROPOSALS_CHANGED = "new-task-proposals-changed";

/**
 * DCR-FR-QQLE: subscribed at the shell, so a raise reaches the author with the
 * task's tab closed, and the store stays current for every surface.
 */
export const onNewTaskProposalsChanged = (
  handler: (payload: NewTaskProposalsChangedPayload) => void,
): Promise<UnlistenFn> =>
  listenProject<NewTaskProposalsChangedPayload>(NEW_TASK_PROPOSALS_CHANGED, (event) =>
    handler(event.payload),
  );
