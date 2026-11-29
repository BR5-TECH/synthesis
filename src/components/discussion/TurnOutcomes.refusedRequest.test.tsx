import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";

import { TurnOutcomes } from "./DiscussionParts";
import type { AgentTurn, Discussion } from "../../types";

afterEach(cleanup);

const thread = { id: "d1", resolved: false } as unknown as Discussion;

const refused: AgentTurn = {
  id: "turn-1",
  agentId: "a",
  nickname: "arch",
  origin: { kind: "artifact" },
  triggerCommentId: "c",
  state: "failed",
  failure: "refused_request",
  tlsFailure: null,
  providerMessage: "No endpoints found that support tool use.",
  retryPermitted: true,
  startedAt: "t",
  endedAt: "t",
  activeToolCalls: [],
  imagesOmitted: false,
} as unknown as AgentTurn;

describe("a turn whose request the provider refused", () => {
  it("CTA-FR-GGWV, CTA-FR-ZDDI, AGC-FR-MPWR: the failed contribution states the refusal, then the provider message, and offers Retry", () => {
    render(<TurnOutcomes failedTurn={refused} thread={thread} />);
    const card = screen.getByTestId("comment-failed");
    expect(card).toHaveTextContent("arch could not produce a response.");
    expect(screen.getByTestId("comment-failed-detail")).toHaveTextContent(
      "The agent's provider refused the request. No endpoints found that support tool use.",
    );
    expect(card).not.toHaveTextContent("could not be reached");
    expect(card).not.toHaveTextContent("refused_request");
    expect(screen.getByTestId("comment-failed-retry")).toBeInTheDocument();
  });

  it("CTA-FR-GGWV: a refusal with no provider message states the sentence alone", () => {
    render(
      <TurnOutcomes failedTurn={{ ...refused, providerMessage: null }} thread={thread} />,
    );
    expect(screen.getByTestId("comment-failed-detail")).toHaveTextContent(
      /^The agent's provider refused the request\.$/,
    );
  });
});
