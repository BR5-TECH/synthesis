/**
 * The displayable text and the log code of a refusal of a Factory operation
 * (`FOR-factory-orchestrator.md`, `DIB-decision-inbox.md`,
 * `SPL-spend-and-limits.md`, `HLI-hld-index.md`). The backend refuses with a
 * typed error (`{ code, message, key? }`); an older or a mocked backend can
 * refuse with the bare code as a string.
 */

import { GITHUB_RATE_LIMITED, isRateLimitError, rateLimitMessage } from "../rateLimitError";

/** Text for the codes that a bare string refusal can carry. */
const CODE_TEXT: Record<string, string> = {
  no_project_open: "No project is open.",
  stale_plan: "The plan changed.",
  not_approvable: "This item cannot be approved.",
  delivered_outside: "GitHub reports this item as done, so it takes no approval.",
  no_text: "The item has no text.",
  unknown_item: "The item is not in the plan.",
  paused: "New runs are paused.",
  cost_gate: "A cost limit is reached.",
  scope_changed: "The work changed since you read it.",
  go_in_progress: "Another Go runs. Wait for it.",
  head_moved: "New commits arrived. Look at the pull request again.",
  not_green: "The pull request changed. Look at its state again.",
  flow_invalid: "The change makes the plan not valid.",
  factory_settings_invalid: "The Factory setting is not valid.",
  limit_invalid: "The limit is not valid.",
  // PCR-FR-XKKQ, EDN-FR-TSRK: the refusals of the accept of an HLD edit.
  anchor_lost: "The text that this edit changes is not at the place where it goes. Use Change… to choose another place.",
  destination_required: "Choose where this edit goes with Change….",
  destination_missing: "The place of this edit is not there any more. Choose another one with Change….",
  unknown_destination: "The place of this edit is not there any more. Choose another one with Change….",
  limit_scope_unsupported: "The project has no limit. Set the limit of a milestone or of a release.",
};

/** The code of a refusal. A code holds no name and no description, so a log can carry it. */
export function factoryErrorCode(reason: unknown): string {
  if (reason && typeof reason === "object" && "code" in reason) {
    const code = (reason as { code: unknown }).code;
    if (typeof code === "string" && code !== "") return code;
  }
  if (typeof reason === "string" && /^[a-z_]+$/.test(reason)) return reason;
  if (isRateLimitError(reason)) return GITHUB_RATE_LIMITED;
  // The text of a thrown Error is free text, so the log does not carry it.
  return "unknown";
}

/** The displayable text of a refusal. */
export function factoryErrorMessage(reason: unknown): string {
  if (reason && typeof reason === "object" && "message" in reason) {
    const message = (reason as { message: unknown }).message;
    if (typeof message === "string" && message !== "")
      return CODE_TEXT[message] ?? rateLimitMessage(message) ?? message;
  }
  // GTC-FR-HZXW: a rate limit says when requests can start again.
  const limited = rateLimitMessage(reason);
  if (limited) return limited;
  const code = factoryErrorCode(reason);
  if (CODE_TEXT[code]) return CODE_TEXT[code];
  if (typeof reason === "string" && reason !== "") return reason;
  return `The Factory operation failed (${code}).`;
}

/** PSS-FR-YIKN: the settings key that a refusal names, or null. */
export function factoryErrorKey(reason: unknown): string | null {
  if (reason && typeof reason === "object" && "key" in reason) {
    const key = (reason as { key: unknown }).key;
    if (typeof key === "string" && key !== "") return key;
  }
  return null;
}
