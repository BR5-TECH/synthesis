/**
 * The event of the run steering log (`../specifications/core/RST-run-steering.md`
 * RST-FR-NUZP). It holds no text.
 */
import type { UnlistenFn } from "@tauri-apps/api/event";

import { listenProject } from "./projectEvents";

/** RST-FR-NUZP: an entry of a run's steering log changed. */
export const GRADUATION_STEERING_CHANGED = "graduation-steering-changed";

/** RST-FR-NUZP: what the event carries. */
export interface GraduationSteeringChangedPayload {
  runId: string;
  steeringId: string;
  state: string;
}

/** GRU-FR-XGJH / RSG-FR-OMHT: listen for a change of a run's steering log. */
export const onGraduationSteeringChanged = (
  handler: (payload: GraduationSteeringChangedPayload) => void,
): Promise<UnlistenFn> =>
  listenProject<GraduationSteeringChangedPayload>(GRADUATION_STEERING_CHANGED, (event) =>
    handler(event.payload),
  );
