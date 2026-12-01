import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { AdvisorsListView, SynthesisLabel, isSynthesis } from "./GroupMarks";
import type { AdvisorsList, Attachment } from "../../types";

afterEach(cleanup);

const advisors: AdvisorsList = {
  kind: "advisors",
  advisors: [
    {
      handle: "sec",
      state: "finished",
      points: ["Key rotation is missing"],
      questions: ["Who owns the keys?"],
    },
    { handle: "ops", state: "skipped", reason: "timed_out" },
    { handle: "dev", state: "skipped", reason: "failed" },
  ],
};

describe("Synthesis label and Advisors list", () => {
  it("CVP-FR-OMAS: a comment with the synthesis attachment shows the Synthesis label", () => {
    const attachments: Attachment[] = [{ kind: "synthesis" }];
    expect(isSynthesis(attachments)).toBe(true);
    render(<SynthesisLabel attachments={attachments} />);
    expect(screen.getByTestId("comment-synthesis-label")).toHaveTextContent("Synthesis");
  });

  it("CVP-FR-OMAS: an ordinary comment shows no label", () => {
    render(<SynthesisLabel attachments={[]} />);
    expect(screen.queryByTestId("comment-synthesis-label")).toBeNull();
  });

  it("CVP-FR-HRGH: the Advisors list is collapsed and shows how many advisors it holds", () => {
    render(<AdvisorsListView attachment={advisors} />);
    const toggle = screen.getByTestId("advisors-toggle");
    expect(toggle).toHaveTextContent("Advisors (3)");
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByTestId("advisor-entry")).toBeNull();
  });

  it("CVP-FR-HRGH, CVP-FR-VPKO: the keyboard expands it, and each advisor shows points, questions, or the reason it was skipped", async () => {
    const user = userEvent.setup();
    render(<AdvisorsListView attachment={advisors} />);
    screen.getByTestId("advisors-toggle").focus();
    await user.keyboard("{Enter}");
    expect(screen.getByTestId("advisors-toggle")).toHaveAttribute("aria-expanded", "true");
    const entries = screen.getAllByTestId("advisor-entry");
    expect(entries).toHaveLength(3);
    expect(entries[0]).toHaveTextContent("@sec");
    expect(entries[0]).toHaveTextContent("Key rotation is missing");
    expect(entries[0]).toHaveTextContent("Who owns the keys?");
    expect(entries[1]).toHaveTextContent("@ops");
    expect(entries[1]).toHaveTextContent("skipped: timed out");
    expect(entries[2]).toHaveTextContent("skipped: failed");
    await user.keyboard("{Enter}");
    expect(screen.queryByTestId("advisor-entry")).toBeNull();
  });

  it("CVP-FR-VPKO, CMS-FR-KVDV: each round shows what Meta asked, then each advisor with its role, its points, and the questions it suggests to ask the author", async () => {
    const user = userEvent.setup();
    const rounds: AdvisorsList = {
      kind: "advisors",
      rounds: [
        {
          question: "Is the rollout safe?",
          advisors: [
            {
              handle: "sec",
              title: "Security reviewer",
              state: "finished",
              points: ["Keys rotate by hand"],
              questions: ["Who owns the keys?"],
            },
            { handle: "ops", state: "skipped", reason: "cancelled" },
          ],
        },
        {
          question: "And the cost?",
          advisors: [{ handle: "sec", title: "Security reviewer", state: "finished", points: ["Low"] }],
        },
      ],
    };
    render(<AdvisorsListView attachment={rounds} driver="helga" />);
    // CVP-FR-HRGH: the count is the number of distinct advisors.
    expect(screen.getByTestId("advisors-toggle")).toHaveTextContent("Advisors (2)");
    await user.click(screen.getByTestId("advisors-toggle"));
    const sections = screen.getAllByTestId("advisor-round");
    expect(sections).toHaveLength(2);
    expect(within(sections[0]).getByTestId("advisor-round-question")).toHaveTextContent(
      "@helga asked",
    );
    expect(within(sections[0]).getByTestId("advisor-round-question")).toHaveTextContent(
      "Is the rollout safe?",
    );
    expect(within(sections[1]).getByTestId("advisor-round-question")).toHaveTextContent(
      "And the cost?",
    );
    const [sec, ops] = within(sections[0]).getAllByTestId("advisor-entry");
    expect(within(sec).getByTestId("advisor-role")).toHaveTextContent("Security reviewer");
    expect(within(sec).getByTestId("advisor-points")).toHaveTextContent("Keys rotate by hand");
    expect(within(sec).getByTestId("advisor-questions")).toHaveTextContent("Suggests asking you");
    expect(within(sec).getByTestId("advisor-questions")).toHaveTextContent("Who owns the keys?");
    expect(within(ops).queryByTestId("advisor-role")).toBeNull();
    expect(ops).toHaveTextContent("skipped: cancelled");
  });

  it("CMS-FR-KVDV: a list stored before rounds shows as one round with no question", async () => {
    const user = userEvent.setup();
    render(<AdvisorsListView attachment={advisors} driver="helga" />);
    await user.click(screen.getByTestId("advisors-toggle"));
    expect(screen.getAllByTestId("advisor-round")).toHaveLength(1);
    expect(screen.queryByTestId("advisor-round-question")).toBeNull();
  });

  it("CVP-FR-HRGH: a list with no round shows nothing", () => {
    render(<AdvisorsListView attachment={{ rounds: [] }} />);
    expect(screen.queryByTestId("advisors-list")).toBeNull();
  });
});
