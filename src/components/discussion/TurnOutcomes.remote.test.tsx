/** A failed turn of a remote agent (`AGT-agents.md` AGT-FR-CEYS). */
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";

import { TurnOutcomes } from "./DiscussionParts";
import type { AgentTurn, Discussion } from "../../types";

afterEach(cleanup);

const thread = { id: "d1", resolved: false } as unknown as Discussion;

const failed = (over: Partial<AgentTurn>) =>
  ({
    id: "turn-1",
    agentId: "remote:a1:translator",
    nickname: "polyglot",
    state: "failed",
    providerMessage: null,
    tlsFailure: null,
    retryPermitted: true,
    ...over,
  }) as AgentTurn;

describe("a failed turn of a remote agent", () => {
  it.each([
    ["remote_unavailable", "needs_token", "This agent needs a token."],
    ["remote_unavailable", "something_new", "The remote agent can not answer now."],
    ["remote_failed", "The <b>model</b> stopped.", "The remote agent reported an error. The <b>model</b> stopped."],
    ["remote_failed", null, "The remote agent reported an error."],
    ["remote_too_large", null, "The remote agent sent more data than one turn can receive."],
    ["unreachable", null, "There is no connection to the remote agent, or the connection was lost."],
    ["timed_out", null, "The remote agent did not answer in time."],
    ["rejected", null, "The remote agent refused the token."],
    ["refused_request", "a body", "The remote agent refused the request."],
    ["invalid_response", null, "The answer of the remote agent can not be read."],
    ["empty_reply", null, "The remote agent answered with nothing."],
    ["keychain_unavailable", null, "The system keychain is unavailable, so the agent could not be reached."],
  ] as const)("AGT-FR-CEYS, AGT-FR-WPNC: %s with %s says the cause, with the mark and Retry", (failure, providerMessage, cause) => {
    render(<TurnOutcomes failedTurn={failed({ failure, providerMessage })} thread={thread} />);
    expect(screen.getByTestId("comment-failed-detail").textContent).toBe(cause);
    expect(screen.getByTestId("comment-failed")).toHaveTextContent("Remote");
    expect(screen.getByTestId("comment-failed-retry")).toBeInTheDocument();
  });
});
