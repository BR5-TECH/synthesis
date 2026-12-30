/**
 * The toast of an accepted edit that is on its branch and not in the pull request
 * yet (`specifications/ui/PCR-prompt-change-review.md` PCR-FR-UPZE,
 * `specifications/ui/NTF-notifications.md` NTF-FR-TSRL).
 */
import type { EditPushFailedPayload } from "../types";
import { pullRequestNoteReason } from "./graduation/pullRequest";
import { showToast } from "./toasts";

export function showEditPushFailed({ name, branch, reason }: EditPushFailedPayload): void {
  showToast({
    key: `edit-push-failed:${branch}`,
    level: "Error",
    title: "The edit is not in the pull request yet",
    body: `It is on the branch ${branch} of ${name}, and it was not sent to GitHub: ${pullRequestNoteReason(reason)}. The Logs panel has the details. Push the branch to send it.`,
    address: null,
  });
}
