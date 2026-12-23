// The typed error of a GitHub rate limit (GTC-git.md GTC-FR-HZXW).
//
// The backend rejects with the text `github_rate_limited: <time>`, where the
// time is the RFC 3339 end of the limit. This module is the one place that
// words it, so every surface says the same thing.

import { rejectionText } from "./tlsError";

export const GITHUB_RATE_LIMITED = "github_rate_limited";

/** The end of the limit in local time, or null where the text names none. */
function endOf(text: string): string | null {
  const end = new Date(text.slice(GITHUB_RATE_LIMITED.length + 1).trim());
  if (Number.isNaN(end.getTime())) return null;
  return end.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

/** Whether a rejection is a GitHub rate limit, with or without its time. */
export function isRateLimitError(e: unknown): boolean {
  const text = rejectionText(e);
  return text === GITHUB_RATE_LIMITED || text.startsWith(`${GITHUB_RATE_LIMITED}:`);
}

/** The sentence for a GitHub rate limit, or null for any other rejection. */
export function rateLimitMessage(e: unknown): string | null {
  if (!isRateLimitError(e)) return null;
  const end = endOf(rejectionText(e));
  return end
    ? `GitHub limits the requests of this token. They can start again at ${end}.`
    : "GitHub limits the requests of this token. Try again later.";
}
