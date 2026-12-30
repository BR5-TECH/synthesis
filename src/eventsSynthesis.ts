/**
 * The events of the `synthesis` branch store and of the edit redirect.
 */
import type { UnlistenFn } from "@tauri-apps/api/event";
import { listenProject } from "./projectEvents";
import type { EditPushFailedPayload } from "./types/editDestination";
import type { EditRedirectChangedPayload } from "./types/editRedirect";
import type { SynthesisStatus, SynthesisStatusChangedPayload } from "./types";

/**
 * SSC-FR-HYVR: the status of the `synthesis` branch store changed. The payload
 * is the whole status with the `projectId` of its project; another project's
 * event is dropped by `listenProject`.
 */
export const SYNTHESIS_STATUS_CHANGED = "synthesis-status-changed";
export const onSynthesisStatusChanged = (
  handler: (status: SynthesisStatus) => void,
): Promise<UnlistenFn> =>
  listenProject<SynthesisStatusChangedPayload>(SYNTHESIS_STATUS_CHANGED, (event) => {
    const { projectId: _projectId, ...status } = event.payload;
    handler(status);
  });

/** ERS-FR-UTOZ: the edit redirect of the project was set, cleared, or lost its stream. */
export const EDIT_REDIRECT_CHANGED = "edit-redirect-changed";
export const onEditRedirectChanged = (
  handler: (payload: EditRedirectChangedPayload) => void,
): Promise<UnlistenFn> =>
  listenProject<EditRedirectChangedPayload>(EDIT_REDIRECT_CHANGED, (event) =>
    handler(event.payload),
  );

/** EDN-FR-DZOC: an accepted edit is on its branch, and not in the pull request yet. */
export const EDIT_PUSH_FAILED = "edit-push-failed";
export const onEditPushFailed = (handler: (payload: EditPushFailedPayload) => void): Promise<UnlistenFn> =>
  listenProject<EditPushFailedPayload>(EDIT_PUSH_FAILED, (event) => handler(event.payload));

/** CFR-FR-NZAS: the list of the conflicts of the project changed. */
export const SYNTHESIS_CONFLICTS_CHANGED = "synthesis-conflicts-changed";
export const onSynthesisConflictsChanged = (handler: () => void): Promise<UnlistenFn> =>
  listenProject<{ open: number }>(SYNTHESIS_CONFLICTS_CHANGED, () => handler());
