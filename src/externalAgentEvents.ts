/**
 * The event of the external agent connections
 * (`../specifications/core/EXA-external-agent-connections.md`, "Contract surface").
 */
import type { UnlistenFn } from "@tauri-apps/api/event";

import { listenProject } from "./projectEvents";

/** EXA-FR-WCES: a connection of the project was made, removed, or used. */
export const onExternalConnectionsChanged = (handler: () => void): Promise<UnlistenFn> =>
  listenProject<unknown>("external-connections-changed", () => handler());
