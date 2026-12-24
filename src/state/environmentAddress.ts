/**
 * The address of a project in a remote environment
 * (`../../specifications/core/RNC-remote-connection.md` RNC-FR-ADDR).
 *
 * `remote://<environment id>/<path on the host>` stands where a local project
 * has its path. Text for the author shows the path on the host alone.
 */
import { getWindowProjectId } from "../api/invoke";
import { isWindowsPlatform } from "../platform";

const SCHEME = "remote://";

export function parseAddress(path: string): { environment: string; path: string } | null {
  if (!path.startsWith(SCHEME)) return null;
  const rest = path.slice(SCHEME.length);
  const at = rest.indexOf("/");
  if (at <= 0) return null;
  return { environment: rest.slice(0, at), path: rest.slice(at) };
}

export function addressOf(environment: string, path: string): string {
  return `${SCHEME}${environment}${path}`;
}

/** A path as the author knows it. */
export function shownPath(path: string): string {
  return parseAddress(path)?.path ?? path;
}

/** The environment that this window works in, or `null` for this computer. */
export function windowEnvironment(): string | null {
  return parseAddress(getWindowProjectId() ?? "")?.environment ?? null;
}

/**
 * RNU-FR-PLAT: whether the files and the terminals of this window are on a
 * Windows computer. A host has Linux or macOS.
 */
export function projectIsOnWindows(): boolean {
  return windowEnvironment() === null && isWindowsPlatform();
}
