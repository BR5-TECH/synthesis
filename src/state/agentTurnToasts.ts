/**
 * The toast a conversational surface shows when the author stops an agent turn
 * and the stop fails (`CTA-comment-agent-turns.md` CTA-FR-ESAQ, per
 * `NTF-notifications.md` NTF-FR-TSRL).
 */
import { logWarn } from "../logging";
import { showToast } from "./toasts";

/** CTA-FR-ESAQ: the key of the toast. A second failure replaces the first. */
export const AGENT_STOP_FAILED_KEY = "agent-stop-failed";
/** CTA-FR-ESAQ: the sentence the toast says. */
export const AGENT_STOP_FAILED_TEXT = "The agent could not be stopped.";

function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

/**
 * CTA-FR-ESAQ: log the failed `"cancel agent turn"` and show the Error toast.
 * The record names the turn and the surface, and the error the backend gave.
 * The caller puts the turn back as answering.
 */
export function reportAgentStopFailed(turnId: string, surface: string, error: unknown): void {
  logWarn(["frontend", "ai"], "an agent turn could not be cancelled", {
    turnId,
    surface,
    error: errorText(error),
  });
  // The author just acted, so the toast takes the next free slot.
  showToast(
    {
      key: AGENT_STOP_FAILED_KEY,
      level: "Error",
      title: "Agent not stopped",
      body: AGENT_STOP_FAILED_TEXT,
      address: null,
    },
    { priority: true },
  );
}
