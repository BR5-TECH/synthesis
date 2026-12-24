/**
 * The events of the project windows and of the terminal list
 * (`../specifications/core/PWN-project-windows.md`,
 * `../specifications/core/TRS-terminal-sessions.md`).
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import { listenProject } from "./projectEvents";
import { alsoAfterResync } from "./state/resync";
import type { ProjectWindowsSnapshot } from "./types";

/** PWN-FR-NEYF: the list of project windows changed. */
export const PROJECT_WINDOWS_CHANGED = "project-windows-changed";
/** PWN-FR-BYCL: this window must run the close flow of its project. */
export const PROJECT_WINDOW_CLOSE_REQUESTED = "project-window-close-requested";

export const onProjectWindowsChanged = (
  handler: (snapshot: ProjectWindowsSnapshot) => void,
): Promise<UnlistenFn> =>
  listen<ProjectWindowsSnapshot>(PROJECT_WINDOWS_CHANGED, (ev) => handler(ev.payload));

export const onProjectWindowCloseRequested = (
  handler: (projectId: string) => void,
): Promise<UnlistenFn> =>
  listen<{ projectId: string }>(PROJECT_WINDOW_CLOSE_REQUESTED, (ev) =>
    handler(ev.payload.projectId),
  );

/** TRS-FR-EHXS: a session was created, changed state or pin, or closed. */
export const TERMINALS_CHANGED = "terminals-changed";

/** TRM-FR-LAZH: the panel reads the list again on each notice. */
export const onTerminalsChanged = (handler: () => void): Promise<UnlistenFn> =>
  alsoAfterResync(
    listenProject<{ projectId?: string }>(TERMINALS_CHANGED, () => handler()),
    handler,
  );
