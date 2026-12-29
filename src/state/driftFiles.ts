/**
 * The files that an answer of the drift review changes. The shell gives the way
 * to its edit sessions once.
 */
export interface DriftShellRoutes {
  /** Write the text of a file that is not saved yet. False where that failed. */
  saveFile: (path: string) => Promise<boolean>;
}

let routes: DriftShellRoutes | null = null;

export function configureDriftShell(next: DriftShellRoutes | null): void {
  routes = next;
}

/** PCR-FR-14: a text that is not saved reaches the disk before an edit of its file. */
export async function saveFiles(paths: Iterable<string>): Promise<boolean> {
  for (const path of new Set(paths)) if (routes && !(await routes.saveFile(path))) return false;
  return true;
}
