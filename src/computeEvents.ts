/**
 * The events of the compute providers (`../specifications/core/CPV-compute-providers.md`,
 * "Contract surface").
 */
import type { UnlistenFn } from "@tauri-apps/api/event";

import { listenHere } from "./projectEvents";

/** A provider or a machine changed. */
export const onComputeChanged = (handler: () => void): Promise<UnlistenFn> =>
  listenHere("compute-changed", () => handler());

/** CPV-FR-AGSD: what the author must hear about the VMs changed. */
export const onComputeNoticesChanged = (handler: () => void): Promise<UnlistenFn> =>
  listenHere("compute-notices-changed", () => handler());
