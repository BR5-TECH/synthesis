/** The rows of the Dashboard timeline (`TLN-dashboard-timeline.md`). */
import { describe, expect, it } from "vitest";

import type { TimelineDay } from "../../../types/conversation";
import { dateWords, deedsOf, heightOf, marksOf, rowAt, timelineRows, type TimelineRow } from "./timelineModel";

const day = (date: string, marks = 1): TimelineDay => ({
  date,
  marks: Array.from({ length: marks }, (_, n) => ({
    kind: "decided" as const,
    title: `${date} ${n}`,
    detail: "",
    at: `${date}T1${n}:00:00`,
    commentId: null,
    entryId: `${date}-${n}`,
    topicId: null,
  })),
});

/** `D10 Dec`, `*` for a mark, `[Nov]` for a folded month or year, and `(18)` for a folded day. */
const show = (rows: TimelineRow[]) =>
  rows
    .map((r) => (r.kind === "mark" ? "*" : r.kind === "day" ? (r.folded ? `(${r.label})` : `${r.label}${r.month ? ` ${r.month}` : ""}`) : `[${r.label}]`))
    .join(" ");

describe("the rows that show", () => {
  const TODAY = "2026-12-26";
  const days = [day("2025-11-03"), day("2025-12-04"), day("2026-10-02"), day("2026-11-20"), day("2026-12-10", 2), day("2026-12-18", 0), day(TODAY)];
  it.each<[string, TimelineDay[], number, string | null, string]>([
    ["all of it, and the month under its first day", [day("2026-12-10", 2), day("2026-12-18", 0)], 1000, null, "10 Dec * * 18 Today"],
    ["the days with no mark go first", [day("2026-12-10", 2), day("2026-12-18", 0), day(TODAY)], 160, null, "10 Dec * * Today *"],
    ["then the months fold, the oldest first, and an earlier year is one row", days, 260, null, "[2025] [Oct] [Nov] 10 Dec * * Today *"],
    ["then the days before today", days, 200, null, "[2025] [Oct] [Nov] (10) Today *"],
    ["a month that the author opened stays open", days, 225, "2026-11", "[2025] [Oct] 20 Nov * (10) Today *"],
    ["a day that the author opened stays open", days, 200, "2026-12-10", "[2025] [Oct] [Nov] 10 Dec * * Today *"],
    ["nothing", [], 500, null, ""],
  ])("TLN-FR-OMJA, TLN-FR-QSMU, TLN-FR-GDGO: %s", (_name, given, height, opened, expected) => {
    expect(show(timelineRows(given, TODAY, height, opened))).toBe(expected);
  });

  it("TLN-FR-QTYX: a folded row stands for the marks that it hides", () => {
    const [year] = timelineRows(days, TODAY, 200, null);
    expect(marksOf(year).map((m) => m.title)).toEqual(["2025-11-03 0", "2025-12-04 0"]);
    expect(heightOf(timelineRows(days, TODAY, 200, null))).toBeLessThanOrEqual(200);
  });

  it("TLN-FR-GSLE: the ring follows the time of the message that is read", () => {
    const rows = timelineRows([day("2026-12-10", 2), day(TODAY)], TODAY, 1000, null);
    const at = (iso: string | null) => rowAt(rows, iso);
    expect(at(null)).toBe(`${TODAY}-0`);
    expect(at("2026-12-10T10:30:00")).toBe("2026-12-10-0");
    expect(at("2026-12-15T10:00:00")).toBe("2026-12-10-1");
    expect(at("2026-01-01T10:00:00")).toBe("2026-12-10");
    expect(rowAt([], null)).toBeNull();
    // A mark stands at its newest decision, so an earlier message finds it by its topic.
    const topics = { ...day(TODAY, 2) };
    topics.marks = topics.marks.map((m, n) => ({ ...m, topicId: `t${n}` }));
    const own = timelineRows([topics], TODAY, 1000, null);
    expect(rowAt(own, `${TODAY}T10:30:00`, "t1")).toBe(`${TODAY}-1`);
    expect(rowAt(own, `${TODAY}T10:30:00`, "gone")).toBe(`${TODAY}-0`);
    expect(rowAt(own, "2026-12-25T10:30:00", "t1")).toBe(TODAY);
  });

  const deeds = (title: string, ...words: string[]) =>
    deedsOf({ ...day(TODAY).marks[0], title, decisions: words.map((w, n) => ({ entryId: `e${n}`, at: `${TODAY}T10:0${n}:00`, words: w, commentId: null })) }).map((d) => d.words);
  it.each([
    ["the title is not said again", deeds("Card form", "You gave the go for Card form: 2 items approved", "You merged Card form"), ["You gave the go for it: 2 items approved", "You merged it"]],
    ["equal neighbours are one line", deeds("Card form", "You discarded the run of Card form", "You discarded the run of Card form", "You merged Card form"), ["You discarded the run of it, 2 times", "You merged it"]],
    ["one decision about the project is the title", deeds("You resumed new runs", "You resumed new runs"), []],
    ["a topic with no decision", deedsOf(day(TODAY).marks[0]), []],
  ])("TLN-FR-MWFH: %s", (_, lines, expected) => expect(lines).toEqual(expected));

  it("TLN-FR-MWFH: a day in words, with its year where that is not this one", () => {
    expect([dateWords(TODAY, TODAY), dateWords("2025-11-03", TODAY)]).toEqual(["Saturday 26 December", "Monday 3 November 2025"]);
  });
});
