/**
 * What a notice of the VMs says (`../../specifications/ui/RXU-remote-execution-ui.md`
 * RXU-FR-ORPT, `../../specifications/core/CPV-compute-providers.md` CPV-FR-AGSD).
 *
 * The toast comes from `../hooks/useComputeNotices.ts`. A failed delete also
 * goes to the main window's one notification surface
 * (`../hooks/useAppNotifications.ts`), which raises it.
 */
import type { ComputeNotice } from "../types/compute";
import { formatHourly } from "../components/compute/computeText";
import { mintAddress } from "./notificationAddress";
import type { Raise } from "./notifications";
import type { NotificationLevel } from "./toasts";

interface NoticeText {
  level: NotificationLevel;
  title: string;
  body: string;
}

const count = (n: number) => (n === 1 ? "1 VM" : `${n} VMs`);

export const noticeKey = (notice: ComputeNotice) => `compute-notice:${notice.id}`;

export function noticeText(notice: ComputeNotice): NoticeText {
  const n = notice.names.length;
  const price =
    notice.hourly === null ? "can cost money" : `cost ${formatHourly(notice.hourly, notice.currency)}`;
  switch (notice.kind) {
    case "orphans_found":
      return {
        level: "Warn",
        title: "VMs with no record found",
        body: `${count(n)} with no record here ${price}. Check them and destroy those that nobody uses.`,
      };
    case "orphans_destroyed":
      return {
        level: "Info",
        title: "Forgotten VMs destroyed",
        body: `${count(n)} of this computer had no record and passed the end time. The application destroyed: ${notice.names.join(", ")}.`,
      };
    case "destroy_failed":
      return {
        level: "Error",
        title: "A VM could not be destroyed",
        body: `The VM ${notice.names[0]} still exists and ${notice.hourly === null ? "costs money" : `costs ${formatHourly(notice.hourly, notice.currency)}`}. Open the Compute settings, or delete it in the console of the vendor.`,
      };
    case "login_required":
      return {
        level: "Warn",
        title: "Sign in to AWS again",
        body: `The AWS sign-in ended, so the application cannot reach ${count(n)} at AWS or destroy them.`,
      };
    case "edits_waiting":
      return {
        level: "Warn",
        title: "A VM holds work of a closed project",
        body: `Open the project ${notice.projectName} to bring the edits back from the VM ${notice.names[0]}. The VM costs money until then, and the edits are lost when it ends.`,
      };
    case "host_unused":
      return {
        level: "Warn",
        title: `${notice.names[0]} has no project`,
        body: `This VM ${notice.hourly === null ? price : `costs ${formatHourly(notice.hourly, notice.currency)}`}, and no project of this computer is on it. Move a project there, or delete the VM.`,
      };
  }
}

type Listener = (notice: ComputeNotice) => void;
const listeners = new Set<Listener>();

/** The raising surface listens here. Returns the way to stop. */
export function onFailedDestroy(listener: Listener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function reportFailedDestroy(notice: ComputeNotice): void {
  for (const listener of [...listeners]) listener(notice);
}

/** The raise has the key of the toast, so one replaces the other. */
export function failedDestroyRaise(
  notice: ComputeNotice,
  projectKey: string,
  worktree: string,
): Raise {
  return {
    key: noticeKey(notice),
    ...noticeText(notice),
    address: mintAddress(projectKey, worktree, {
      kind: "settings",
      scope: "global",
      section: "compute",
    }),
  };
}
