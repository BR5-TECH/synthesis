/** The live text of a turn (`LVT-live-text.md`, `CTA-comment-agent-turns.md`). */
import { afterEach, beforeEach, expect, it } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";

import { LiveAnswer, LivePreview, useAnswerText } from "../components/discussion/LiveAnswer";
import { agentRoster } from "../components/agentTags";
import type { AgentTurn, Comment, LiveBatch } from "../types";
import { clearLiveText, foldLiveBatch } from "./liveText";

const turn = { id: "t1", agentId: "g", nickname: "Gerald" } as AgentTurn;
const roster = agentRoster([]);

function Host({ last }: { last?: Comment }) {
  return <LiveAnswer text={useAnswerText(turn, last)} roster={roster} />;
}
let number = 0;
const send = (events: LiveBatch["events"], at = number++) =>
  act(() => foldLiveBatch({ turnId: "t1", discussionId: "d1", number: at, events }));
const start = { type: "TEXT_MESSAGE_START", messageId: "m1" } as const;
const text = (delta: string) => ({ type: "TEXT_MESSAGE_CONTENT", messageId: "m1", delta }) as const;
const shown = () => screen.queryByTestId("live-answer")?.textContent ?? null;

beforeEach(() => {
  number = 0;
  clearLiveText();
});
afterEach(cleanup);

it("CTA-FR-YSNS, CTA-FR-DSAU, LVT-FR-EYUC: the text grows, goes when it is set aside, and is not read aloud", () => {
  render(<Host />);
  send([{ type: "RUN_STARTED", threadId: "live:t1", runId: "t1" }, start, text("I look ")]);
  send([text("it **up**.")]);
  expect(shown()).toBe("I look it up.");
  expect(screen.getByTestId("live-answer")).toHaveAttribute("aria-hidden", "true");
  send([{ type: "TEXT_MESSAGE_END", messageId: "m1" }, { type: "MESSAGES_SNAPSHOT", messages: [] }]);
  expect(shown()).toBeNull();
  send([start, text("Yes.")]);
  expect(shown()).toBe("Yes.");
  send([text("\n\n```mermaid\nflowchart TD\n```\n")]);
  expect(shown()).toContain("flowchart TD");
  expect(document.querySelector(".message-diagram")).toBeNull();
  send([{ type: "RUN_FINISHED", threadId: "live:t1", runId: "t1", outcome: { type: "success" } }]);
  expect(shown()).toBeNull();
});

it("LVT-FR-STNQ, CTA-FR-GNJU: a run with a gap, and a run that is joined late, show no text", () => {
  render(<Host />);
  send([start, text("One ")]);
  send([text("three.")], 2);
  expect(shown()).toBeNull();
  send([start, text("Four.")], 3);
  expect(shown()).toBeNull();
  send([{ type: "RUN_FINISHED", threadId: "live:t1", runId: "t1" }], 4);
  send([start, text("Late.")], 5);
  expect(shown()).toBeNull();
});

it("CTA-FR-GNJU: the text goes when the comment that it became shows", () => {
  const stored = { author: { kind: "agent", agentId: "g" }, body: "Yes. <spoken>Yes.</spoken>" } as unknown as Comment;
  const { rerender } = render(<Host />);
  send([start, text("Yes.")]);
  expect(shown()).toBe("Yes.");
  rerender(<Host last={stored} />);
  expect(shown()).toBeNull();
});

it("LVT-FR-CYTT, AGT-FR-CEYS: the reasoning and the latest activity of a remote agent show as plain text", () => {
  render(<LivePreview turnId="t1" />);
  const reasoning = (delta: string) => ({ type: "REASONING_MESSAGE_CONTENT", messageId: "r1", delta }) as const;
  const activity = (text: string, activityType = "remote-activity") =>
    ({ type: "ACTIVITY_SNAPSHOT", messageId: "t1-activity", activityType, content: { text }, replace: true }) as const;
  send([{ type: "REASONING_MESSAGE_START", messageId: "r1", role: "reasoning" }, reasoning("I **check** ")]);
  send([reasoning("the files."), { type: "REASONING_MESSAGE_END", messageId: "r1" }, activity("Reading")]);
  expect(screen.getByTestId("live-reasoning").textContent).toBe("I **check** the files.");
  expect(screen.getByTestId("live-activity").textContent).toBe("Reading");
  send([activity("Writing"), activity("Other", "plan")]);
  expect(screen.getByTestId("live-activity").textContent).toBe("Writing");
  send([{ type: "MESSAGES_SNAPSHOT", messages: [] }]);
  expect(screen.queryByTestId("live-preview")).toBeNull();
});
