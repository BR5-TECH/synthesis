/**
 * The events of the compute providers (`../specifications/core/CPV-compute-providers.md`,
 * "Contract surface").
 */
import type { UnlistenFn } from "@tauri-apps/api/event";

import { listenHere } from "./projectEvents";
import { alsoAfterResync } from "./state/resync";

/** A provider or a machine changed. */
export const onComputeChanged = (handler: () => void): Promise<UnlistenFn> =>
  alsoAfterResync(listenHere("compute-changed", () => handler()), handler);

/** CPV-FR-AGSD: what the author must hear about the VMs changed. */
export const onComputeNoticesChanged = (handler: () => void): Promise<UnlistenFn> =>
  alsoAfterResync(listenHere("compute-notices-changed", () => handler()), handler);

/** CPV-FR-CLDC: a connection test waits for the author. No address ends the wait. */
export const onComputeApprovalChanged = (
  handler: (change: { providerId: string; address: string | null }) => void,
): Promise<UnlistenFn> =>
  listenHere<{ providerId: string; address: string | null }>("compute-approval-changed", (event) =>
    handler(event.payload),
  );
