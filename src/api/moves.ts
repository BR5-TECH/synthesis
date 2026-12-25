/**
 * The move of a project (`../../specifications/core/PMV-project-move.md`,
 * "Contract surface").
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import { invoke } from "./invoke";
import type { MoveCheck, ProjectMove } from "../types";

export const checkProjectMove = (project: string) =>
  invoke<MoveCheck>("check_project_move", { project });

/** `to` is `laptop` or the id of an environment. The event tells the rest. */
export const startProjectMove = (project: string, to: string, newFolder = false) =>
  invoke<void>("start_project_move", { project, to, newFolder });

export const getProjectMove = (project: string) =>
  invoke<ProjectMove | null>("get_project_move", { project });

export const cancelProjectMove = (project: string) =>
  invoke<void>("cancel_project_move", { project });

export const onProjectMoveChanged = (handler: (move: ProjectMove) => void): Promise<UnlistenFn> =>
  listen<ProjectMove>("project-move-changed", (event) => handler(event.payload));

/** PMV-FR-EMHX: the copy on this laptop of a project of an environment. */
export const findLaptopCopy = (project: string) =>
  invoke<string | null>("find_laptop_copy", { project });
