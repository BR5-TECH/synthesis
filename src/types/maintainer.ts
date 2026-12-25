/** The shapes of the Maintainer (`MNT-maintainer.md`), as the backend serializes them. */

/** MNT contract surface: `MaintainerAction`. */
export interface MaintainerAction {
  id: string;
  at: string;
  kind: "message" | "restart" | "hold" | "pause";
  /** Of a message and of a restart. */
  runId: string | null;
  /** The item of the run, or the held item. Null for a pause. */
  itemId: string | null;
  cause: "event" | "author" | "external";
  signals: string[];
  /** The message, the text of the restart, or the reason. Text of an agent. */
  reason: string;
  /** The items that a hold waits for. */
  until: string[];
  /** `stopped_only`: a restart stopped the turn, and it did not start again. */
  outcome: "done" | "stopped_only";
}
