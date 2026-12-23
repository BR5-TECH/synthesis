/**
 * The events of the compute providers (`../specifications/core/CPV-compute-providers.md`,
 * "Contract surface").
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** A provider or a machine changed. */
export const onComputeChanged = (handler: () => void): Promise<UnlistenFn> =>
  listen("compute-changed", () => handler());

/** CPV-FR-AGSD: what the author must hear about the VMs changed. */
export const onComputeNoticesChanged = (handler: () => void): Promise<UnlistenFn> =>
  listen("compute-notices-changed", () => handler());
