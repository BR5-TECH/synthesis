/**
 * The events of the connections to remote environments
 * (`../specifications/core/RNC-remote-connection.md`, "Contract surface").
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import { listenProject } from "./projectEvents";
import type { Environment, EnvironmentStep } from "./types";

/** A known environment, one that was removed, or a step to a new host. */
export type EnvironmentChange =
  | Environment
  | { id: string; removed: true }
  | { id: null; sshHost: string; step: EnvironmentStep; approval: string | null };

export const onEnvironmentChanged = (
  handler: (change: EnvironmentChange) => void,
): Promise<UnlistenFn> =>
  listen<EnvironmentChange>("environment-changed", (event) => handler(event.payload));

/** RNC-FR-SYNC: each view reads its state again. */
export const onProjectResynced = (handler: () => void): Promise<UnlistenFn> =>
  listenProject("project-resynced", () => handler());

/** RNC-FR-HMQE: the connection came back, and no event was missed. */
export const onProjectContinued = (handler: () => void): Promise<UnlistenFn> =>
  listenProject("project-continued", () => handler());

/** RNC-FR-TAKE. */
export const onProjectTaken = (handler: (by: string) => void): Promise<UnlistenFn> =>
  listenProject<{ by: string }>("project-taken", (event) => handler(event.payload.by));
