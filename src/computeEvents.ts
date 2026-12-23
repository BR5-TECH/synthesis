/**
 * The events of the compute providers (`../specifications/core/CPV-compute-providers.md`,
 * "Contract surface").
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** A provider or a machine changed. */
export const onComputeChanged = (handler: () => void): Promise<UnlistenFn> =>
  listen("compute-changed", () => handler());

/** CPV-FR-ORPH: the startup scan found VMs with no record. */
export const onComputeOrphansFound = (handler: (count: number) => void): Promise<UnlistenFn> =>
  listen<{ count: number }>("compute-orphans-found", (event) => handler(event.payload.count));
