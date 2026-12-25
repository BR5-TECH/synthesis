/** The projects of an environment that this laptop knows (RNU-FR-BRWS). */
import * as api from "../../api";
import { parseAddress } from "../../state/environmentAddress";

export interface HostProject {
  name: string;
  /** The path on the host. */
  path: string;
}

const nameOf = (path: string) => path.replace(/\/+$/, "").split("/").pop() || path;

/** The recent projects of the host, and then the ones that are open there. */
export async function hostProjects(environment: string): Promise<HostProject[]> {
  const [recents, open] = await Promise.all([
    api.listRecentProjects().catch(() => []),
    api
      .environmentStatus(environment)
      .then((status) => status.openProjects)
      .catch(() => []),
  ]);
  const found = new Map<string, HostProject>();
  for (const recent of recents ?? []) {
    const address = parseAddress(recent.path);
    if (address?.environment === environment)
      found.set(address.path, { name: recent.name, path: address.path });
  }
  for (const path of open ?? []) {
    if (!found.has(path)) found.set(path, { name: nameOf(path), path });
  }
  return [...found.values()];
}
