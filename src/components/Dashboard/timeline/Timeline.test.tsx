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
  key: title,
  commentIds: commentId ? [commentId] : [],
  topics: [{ id: title, title }],
  decisionCount: 0,
});
const DAYS: TimelineDay[] = [
  {
    date: "2026-12-24",
    firstCommentId: "c1",
    marks: [mark("decided", "You merged Card vault", null), mark("open", "Retry of the vault", "c2"), mark("talk", "Fraud rules", "c3")],
  },
];

function show(search: TimelineSearch | null = null, days = DAYS, read: { readAt: string; readTopic: string } | null = null) {
  const onMark = vi.fn();
  const onDay = vi.fn();
  render(<Timeline days={days} today="2026-12-26" readAt={read?.readAt ?? null} readTopic={read?.readTopic} search={search} onMark={onMark} onDay={onDay} />);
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
    const kinds = screen.getAllByRole("button").map((b) => b.parentElement?.getAttribute("data-mark"));
    expect(kinds).toEqual([null, "decided", "open", "talk", null]);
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
    expect(details).toHaveTextContent(/10:15$/);
    await userEvent.keyboard("{Home}");
    expect(screen.getByRole("tooltip")).toHaveTextContent(/^Thursday 24 DecemberYou merged Card vaultRetry of the vaultFraud rules$/);
    await userEvent.keyboard("{End}");
    expect(screen.getByRole("tooltip")).toHaveTextContent(/^Saturday 26 DecemberNothing was discussed$/);
    await userEvent.tab();
    expect(document.body).toHaveFocus();
  });

  it("TLN-FR-OSPC, TLN-FR-WAVM, TLN-FR-QTYX: a mark shows its first eight topics and its counts, and the search finds each of its messages", async () => {
    const topics = Array.from({ length: 10 }, (_, n) => ({ id: `t${n}`, title: `Topic ${n}` }));
    const vault = { ...mark("decided", "Card vault", "c1"), commentIds: ["c1", "c7"], topics, decisionCount: 2 };
    show({ open: true, query: "vault", commentIds: new Set(["c7"]), times: [] }, [{ date: "2026-12-24", marks: [vault] }]);
    await userEvent.hover(button(/Card vault/));
    expect(screen.getByRole("tooltip")).toHaveTextContent(/^Card vaultTopic 0.*Topic 7and 2 more10 topics, 2 decisions, 10:15$/);
    expect(button(/Card vault/).closest("[data-dim]")).toBeNull();
  });

  it("TLN-FR-AZGJ, TLN-FR-GSLE: the ring stands on the mark of the topic that is read", () => {
    show(null, DAYS, { readAt: "2026-12-24T18:00:00", readTopic: "Retry of the vault" });
    expect(screen.getAllByRole("button", { current: true })).toEqual([button(/Retry of the vault/)]);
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

  it("TLN-FR-QSMU, TLN-FR-AODQ: a month that the author opens shows its days, and its first day has the focus", async () => {
    const height = vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(100);
    show(null, [{ date: "2026-11-03", marks: [DAYS[0].marks[0]] }, { date: "2026-11-05", marks: [DAYS[0].marks[1]] }, ...DAYS]);
    await userEvent.click(button(/^Nov, 2 days. Open$/));
    expect(button(/^Tuesday 3 November, 1 entry. Open$/)).toHaveFocus();
    height.mockRestore();
  });

  it("TLN-FR-ZLQH: with no day there is no timeline", () => {
    show(null, []);
    expect(screen.queryByTestId("timeline")).toBeNull();
  });
});
