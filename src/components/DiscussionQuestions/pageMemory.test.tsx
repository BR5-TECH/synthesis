/**
 * A question block that mounts again shows the page of the last move in its
 * set (`../../../specifications/ui/DQA-discussion-question-answering.md`
 * DQA-FR-PHKE, DQA-FR-GVSA). A tab switch unmounts the block, so each test
 * unmounts it and renders it again.
 */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { DiscussionQuestions } from "./index";
import { forgetEveryDraft, forgetSet } from "../../state/questionAnswerDrafts";
import { resetVoiceQuestionsForTest } from "../../voice/voiceQuestions";
import { resetLogBufferForTest } from "../../logging";
import type { PendingQuestionSet } from "../../types";

function setOf(setId: string, count: number): PendingQuestionSet {
  return {
    setId,
    discussionId: "t1",
    askedBy: { kind: "agent", agentId: "a1", handle: "arch", title: "Architect" },
    askedAt: "2026-09-10T12:00:00Z",
    questions: Array.from({ length: count }, (_, index) => ({
      position: index + 1,
      text: `Question ${index + 1}?`,
      options: [{ position: 1, value: `one for ${index + 1}` }],
    })),
  };
}

function draw(set: PendingQuestionSet) {
  return render(
    <DiscussionQuestions
      set={set}
      onSubmit={vi.fn().mockResolvedValue(undefined)}
      onSubmitted={vi.fn()}
      describeError={(reason) => `refused: ${reason}`}
    />,
  );
}

const next = () => screen.getByTestId("discussion-questions-next");
const previous = () => screen.getByTestId("discussion-questions-previous");

describe("the page of a question block (DQA-FR-PHKE)", () => {
  beforeEach(() => {
    forgetEveryDraft();
    resetVoiceQuestionsForTest();
    resetLogBufferForTest();
  });
  afterEach(cleanup);

  it("DQA-FR-PHKE: a block that mounts again shows the page the author turned to", () => {
    const view = draw(setOf("s1", 3));
    fireEvent.click(next());
    fireEvent.click(next());
    fireEvent.click(previous());
    expect(screen.getByText("Question 2?")).toBeInTheDocument();
    view.unmount();

    draw(setOf("s1", 3));
    expect(screen.getByText("Question 2?")).toBeInTheDocument();
  });

  it("DQA-FR-PHKE, DQA-FR-GVSA: the kept page belongs to its set, and another set opens on its first question", () => {
    const view = draw(setOf("s1", 3));
    fireEvent.click(next());
    view.unmount();

    draw(setOf("s2", 3));
    expect(screen.getByText("Question 1?")).toBeInTheDocument();
  });

  it("DQA-FR-PHKE, DQA-FR-HCTM: a set whose draft is gone opens on its first question", () => {
    const view = draw(setOf("s1", 3));
    fireEvent.click(next());
    view.unmount();
    forgetSet("s1");

    draw(setOf("s1", 3));
    expect(screen.getByText("Question 1?")).toBeInTheDocument();
  });

  it("DQA-FR-PHKE, DQA-FR-DYFR: a kept page past the end of a re-read set shows its last question", () => {
    const view = draw(setOf("s1", 3));
    fireEvent.click(next());
    fireEvent.click(next());
    view.unmount();

    draw(setOf("s1", 2));
    expect(screen.getByText("Question 2?")).toBeInTheDocument();
  });
});
