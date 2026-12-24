/**
 * The choice of a file or a folder of the project
 * (`../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-PICK).
 *
 * The native dialog shows this computer. The files of a project in a remote
 * environment are on its host, so a window of one asks through the folder
 * browser of the host. `HostPickerHost` draws it.
 */
import { useSyncExternalStore } from "react";
import { open as openDialog, type OpenDialogOptions } from "@tauri-apps/plugin-dialog";

import { shownPath, windowEnvironment } from "./environmentAddress";

export interface HostPick {
  environment: string;
  title: string;
  directory: boolean;
  start: string;
  answer: (path: string | null) => void;
}

let pick: HostPick | null = null;
const listeners = new Set<() => void>();

function publish(next: HostPick | null): void {
  pick = next;
  for (const listener of listeners) listener();
}

/** Ask for a path of the host. `null` is a cancel. */
export function pickOnHost(
  environment: string,
  options: { title: string; directory: boolean; start?: string },
): Promise<string | null> {
  pick?.answer(null);
  return new Promise((resolve) => {
    publish({
      environment,
      title: options.title,
      directory: options.directory,
      start: options.start ?? "",
      answer: (path) => {
        publish(null);
        resolve(path);
      },
    });
  });
}

/** Ask for one path where the project is. `null` is a cancel. */
export async function pickProjectPath(
  options: Omit<OpenDialogOptions, "multiple"> & { title: string },
): Promise<string | null> {
  const environment = windowEnvironment();
  if (environment) {
    return pickOnHost(environment, {
      title: options.title,
      directory: options.directory === true,
      start: options.defaultPath ? shownPath(options.defaultPath) : "",
    });
  }
  const picked = await openDialog({ ...options, multiple: false });
  return typeof picked === "string" ? picked : null;
}

export function useHostPick(): HostPick | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => pick,
  );
}

export function resetHostPickerForTest(): void {
  pick = null;
  listeners.clear();
}
