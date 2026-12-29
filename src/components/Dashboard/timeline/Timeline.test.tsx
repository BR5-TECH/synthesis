/**
 * The marks at the left of the Dashboard (`TLN-dashboard-timeline.md`). The
 * rules of the rows are in `timelineModel.test.ts`.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { TimelineDay, TimelineMark } from "../../../types/conversation";
import { Timeline, type TimelineSearch } from "./Timeline";

afterEach(cleanup);

const mark = (kind: TimelineMark["kind"], title: string, commentId: string | null): TimelineMark => ({
  kind,
  title,
  detail: kind === "open" ? "Card form needs it" : "",
  at: "2026-12-24T10:15:00",
  commentId,
  entryId: null,
  topicId: title,
});
const DAYS: TimelineDay[] = [
  {
    date: "2026-12-24",
    firstCommentId: "c1",
    marks: [mark("decided", "You merged Card vault", null), mark("open", "Retry of the vault", "c2"), mark("talk", "Fraud rules", "c3")],
  },
];

function show(search: TimelineSearch | null = null, days = DAYS) {
  const onMark = vi.fn();
  const onDay = vi.fn();
  render(<Timeline days={days} today="2026-12-26" readAt={null} search={search} onMark={onMark} onDay={onDay} />);
  return { onMark, onDay };
}
const button = (name: RegExp) => screen.getByRole("button", { name });

describe("the timeline", () => {
  it("TLN-FR-AZGJ, TLN-FR-AODQ, TLN-FR-YOEH: each mark names its kind in words, and it and its day go to their place", async () => {
    const { onMark, onDay } = show();
    expect(screen.getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual([
      "Thursday 24 December",
      "Thursday 24 December. Decided. You merged Card vault",
      "Thursday 24 December. Open, a decision is expected. Retry of the vault",
      "Thursday 24 December. Talk, no decision needed. Fraud rules",
      "Saturday 26 December",
    ]);
    await userEvent.click(button(/Retry of the vault/));
    expect(onMark).toHaveBeenCalledWith(DAYS[0].marks[1]);
    await userEvent.click(button(/^Thursday 24 December$/));
    expect(onDay).toHaveBeenCalledWith(DAYS[0]);
  });

  it("TLN-FR-MWFH, TLN-FR-ABMT: one stop of the tab order, the keys move, and the focus shows the details", async () => {
    show();
    await userEvent.tab();
    expect(button(/^Saturday 26 December$/)).toHaveFocus();
    await userEvent.keyboard("{Home}{ArrowDown}{ArrowDown}");
    expect(button(/Retry of the vault/)).toHaveFocus();
    const details = screen.getByRole("tooltip");
    expect(details).toHaveTextContent("Retry of the vault");
    expect(details).toHaveTextContent("Card form needs it");
    expect(details).toHaveTextContent("Thursday 24 December, 10:15");
    await userEvent.tab();
    expect(document.body).toHaveFocus();
  });

  it("TLN-FR-MWFH, TLN-FR-QTYX: a mark of a topic shows its newest eight decisions, and the search finds the message of each one", async () => {
    const decisions = Array.from({ length: 10 }, (_, n) => ({ entryId: `e${n}`, at: `2026-12-24T10:0${n}:00`, words: `You answered: ${n}`, commentId: n === 0 ? "c7" : null }));
    show({ open: true, query: "vault", commentIds: new Set(["c7"]), times: [] }, [{ date: "2026-12-24", marks: [{ ...mark("decided", "Card vault", null), decisions }] }]);
    await userEvent.hover(button(/Card vault/));
    const details = screen.getByRole("tooltip");
    expect(details).toHaveTextContent(/^Card vault2 before10:02You answered: 2/);
    expect(details).toHaveTextContent(/10:09You answered: 9$/);
    expect(button(/Card vault/).closest("[data-dim]")).toBeNull();
  });

  it("TLN-FR-QTYX: a day whose found message has no mark keeps its colour", () => {
    show({ open: true, query: "vault", commentIds: new Set(["c99"]), times: ["2026-12-26T09:00:00"] });
    const lit = [...screen.getByTestId("timeline").querySelectorAll(":scope > div:not([data-dim]) button")].map((b) => b.getAttribute("aria-label"));
    expect(lit).toEqual(["Saturday 26 December"]);
  });

  it("TLN-FR-QTYX: with a query, the marks and the days with no result are dimmed", () => {
    show({ open: true, query: "vault", commentIds: new Set(["c2"]), times: [] });
    const dimmed = [...screen.getByTestId("timeline").querySelectorAll("[data-dim] button")].map((b) => b.getAttribute("aria-label"));
    expect(dimmed).toEqual([
      "Thursday 24 December. Decided. You merged Card vault",
      "Thursday 24 December. Talk, no decision needed. Fraud rules",
      "Saturday 26 December",
    ]);
  });

  it("TLN-FR-ZLQH: with no day there is no timeline", () => {
    show(null, []);
    expect(screen.queryByTestId("timeline")).toBeNull();
  });
});
