/**
 * The end of a move, as a toast in the window that shows the project on its
 * destination (`../../specifications/ui/NTF-notifications.md` NTF-FR-VSHL).
 */
import { showToast, showToastWhenRootOpens, type ToastRow } from "./toasts";

export const PROJECT_MOVED_KEY = "project-moved";

interface ProjectMovedToast {
  /** The project id on the destination. */
  project: string;
  name: string;
  /** What the author calls the destination. */
  place: string;
  /** Where the other copy is. */
  body: string;
  /** What the author must do again there. */
  rows: readonly ToastRow[];
}

/** It shows when the project is open here, because the opening removes each toast. */
export function showProjectMoved({ project, name, place, body, rows }: ProjectMovedToast): void {
  showToastWhenRootOpens(project, {
    key: PROJECT_MOVED_KEY,
    level: "Info",
    title: `${name} is on ${place}`,
    body,
    address: null,
    ...(rows.length > 0 && { rows }),
  });
}

/** MPU-FR-LRGE: the dialog closed, and the VM that it made is there and costs. */
export function showVmStays(name: string, price: string): void {
  showToast(
    {
      key: "vm-stays",
      level: "Warn",
      title: `${name} is ready, and the project did not move`,
      body: `The VM costs ${price}. Move the project again, or delete the VM in Settings → Machines → Environments.`,
      address: null,
    },
    { priority: true },
  );
}
