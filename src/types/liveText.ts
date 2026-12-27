// The live text of a turn (`../../specifications/ai/LVT-live-text.md`).
import type { AGUIEvent } from "@ag-ui/core";

/** An event as it comes over the channel: its `type` is a plain text there. */
type OnTheWire<E> = E extends { type: infer T extends string } ? Omit<E, "type"> & { type: `${T}` } : never;

/** LVT contract surface `LiveBatch`: the AG-UI 1.0 events of one turn, in order. */
export interface LiveBatch {
  turnId: string;
  discussionId: string;
  /** LVT-FR-STNQ: 0, 1, 2, … for each turn. */
  number: number;
  events: OnTheWire<AGUIEvent>[];
}
