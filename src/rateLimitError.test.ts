import { describe, expect, it } from "vitest";

import { appErrorMessage } from "./components/GithubApps";
import { tokenErrorMessage } from "./components/GithubTokens";
import { newDraftMessage } from "./components/DraftDiscussion/messages";
import { stackCauseWords } from "./components/CreatePullRequest/stackMessages";
import { rejectionMessage } from "./components/Git/errors";
import { identityBlockFor } from "./hooks/useComments";
import { rateLimitMessage } from "./rateLimitError";
import { factoryErrorMessage } from "./state/factoryErrors";
import { githubPollingErrorMessage } from "./state/githubPolling";
import { protectionCause } from "./state/mainBranchWrite/wording";
import { publicationErrorText, updateErrorText } from "./state/publicationChoice";

const WIRE = "github_rate_limited: 2026-12-23T10:05:00Z";
const END = new Date("2026-12-23T10:05:00Z").toLocaleTimeString([], {
  hour: "2-digit",
  minute: "2-digit",
});

describe("a GitHub rate limit in words (GTC-FR-HZXW)", () => {
  it("GTC-FR-HZXW: names the local end of the limit, and leaves other errors alone", () => {
    const sentence = `GitHub limits the requests of this token. They can start again at ${END}.`;
    expect(rateLimitMessage(WIRE)).toBe(sentence);
    expect(rateLimitMessage(new Error(`Error: ${WIRE}`))).toBe(sentence);
    expect(rateLimitMessage("github_rate_limited")).toContain("Try again later.");
    expect(rateLimitMessage("github_token_rejected")).toBeNull();
    expect(rateLimitMessage(undefined)).toBeNull();
  });

  it.each<[string, (error: string) => string | undefined]>([
    ["the Git panel", (e) => rejectionMessage(e)],
    ["the stack toast", (e) => stackCauseWords(e)],
    ["the main branch dialog", (e) => protectionCause(e)],
    ["the ready tasks", (e) => githubPollingErrorMessage(e)],
    ["the publication", (e) => publicationErrorText(e)],
    ["the update of an issue", (e) => updateErrorText(e)],
    ["the tokens", (e) => tokenErrorMessage(e)],
    ["the Apps", (e) => appErrorMessage(e)],
    ["the Factory", (e) => factoryErrorMessage(e)],
    ["a Factory object", (e) => factoryErrorMessage({ code: "write", message: e })],
    ["a decision", (e) => newDraftMessage(e, "fallback")],
    ["the comments", (e) => identityBlockFor(e)?.message],
  ])("GTC-FR-HZXW: %s says that GitHub limits the requests, and until when", (_name, words) => {
    const text = words(WIRE);
    expect(text).toContain("GitHub limits the requests");
    expect(text).toContain(END);
    expect(text).not.toContain("github_rate_limited");
  });
});
