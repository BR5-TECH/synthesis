/**
 * The pure parts of the Dashboard timeline (`TLN-dashboard-timeline.md`): the
 * rows that show in a given height, and which of them the author reads now.
 * Dates are the local dates that the core gives, so no time zone moves a day.
 */
import type { TimelineDay, TimelineMark } from "../../../types/conversation";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const FULL_MONTHS = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December",
];
const WEEKDAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/** The heights of the rows in pixels. `dashboard-timeline.css` draws the same. */
export const ROW_HEIGHT = { mark: 24, day: 30, dayWithMonth: 42, fold: 30 } as const;

export type TimelineRow =
  | { kind: "year"; key: string; label: string; days: TimelineDay[] }
  | { kind: "month"; key: string; label: string; days: TimelineDay[] }
  | { kind: "day"; key: string; label: string; month: string | null; day: TimelineDay; folded: boolean }
  | { kind: "mark"; key: string; day: TimelineDay; mark: TimelineMark };

const monthOf = (date: string) => date.slice(0, 7);
const yearOf = (date: string) => date.slice(0, 4);

/** `Saturday 26 December`, with the year where it is not that of `today`. */
export function dateWords(date: string, today: string): string {
  const [year, month, day] = date.split("-").map(Number);
  const weekday = WEEKDAYS[new Date(Date.UTC(year, month - 1, day)).getUTCDay()];
  const words = `${weekday} ${day} ${FULL_MONTHS[month - 1]}`;
  return yearOf(date) === yearOf(today) ? words : `${words} ${year}`;
}

/** The identity of a mark, for a key and for the search. */
export const markKey = (mark: TimelineMark): string => mark.entryId ?? mark.topicId ?? `${mark.at}:${mark.title}`;

function rowsOf(days: readonly TimelineDay[], today: string, folded: ReadonlySet<string>): TimelineRow[] {
  const rows: TimelineRow[] = [];
  let month: string | null = null;
  for (const day of days) {
    const thisMonth = monthOf(day.date);
    if (folded.has(thisMonth)) {
      const year = yearOf(day.date);
      const last = rows[rows.length - 1];
      // TLN-FR-GDGO: the folded months of an earlier year are one row.
      if (year !== yearOf(today)) {
        if (last?.kind === "year" && last.key === year) last.days.push(day);
        else rows.push({ kind: "year", key: year, label: year, days: [day] });
      } else if (last?.kind === "month" && last.key === thisMonth) last.days.push(day);
      else rows.push({ kind: "month", key: thisMonth, label: MONTHS[Number(day.date.slice(5, 7)) - 1], days: [day] });
      month = null;
      continue;
    }
    const isToday = day.date === today;
    const isFolded = folded.has(day.date);
    rows.push({
      kind: "day",
      key: day.date,
      label: isToday ? "Today" : String(Number(day.date.slice(8, 10))),
      month: !isToday && month !== thisMonth ? MONTHS[Number(day.date.slice(5, 7)) - 1] : null,
      day,
      folded: isFolded && day.marks.length > 0,
    });
    month = thisMonth;
    if (!isFolded) for (const mark of day.marks) rows.push({ kind: "mark", key: markKey(mark), day, mark });
  }
  return rows;
}

export function heightOf(rows: readonly TimelineRow[]): number {
  return rows.reduce((sum, row) => {
    if (row.kind === "mark") return sum + ROW_HEIGHT.mark;
    if (row.kind === "day") return sum + (row.month ? ROW_HEIGHT.dayWithMonth : ROW_HEIGHT.day);
    return sum + ROW_HEIGHT.fold;
  }, 0);
}

/**
 * TLN-FR-QSMU, TLN-FR-GDGO: the rows that show in `height`. The days with no
 * mark go first. Then the months before the current one fold, the oldest first,
 * and then the days before today. `opened` is the year, the month, or the day that the author opened:
 * it does not fold.
 */
export function timelineRows(
  days: readonly TimelineDay[],
  today: string,
  height: number,
  opened: string | null,
): TimelineRow[] {
  let all = [...days];
  if (all.length > 0 && !all.some((d) => d.date === today)) all.push({ date: today, marks: [] });
  all.sort((a, b) => a.date.localeCompare(b.date));
  if (heightOf(rowsOf(all, today, new Set())) > height) {
    all = all.filter((d) => d.marks.length > 0 || d.date === today);
  }
  const months = [...new Set(all.map((d) => monthOf(d.date)))].filter((m) => m !== monthOf(today));
  const kept = (key: string) => opened !== null && (key === opened || (opened.length === 4 && key.startsWith(opened)));
  const before = all.filter((d) => d.date !== today && d.marks.length > 0 && d.date !== opened).map((d) => d.date);
  const inOpened = (date: string) => opened !== null && opened.length < 10 && date.startsWith(opened);
  const candidates = [
    ...months.filter((m) => !kept(m) && !(opened !== null && opened.length === 10 && opened.startsWith(m))),
    // The days of the month that the author opened fold last.
    ...before.filter((date) => !inOpened(date)),
    ...before.filter(inOpened),
  ];
  const folded = new Set<string>();
  let rows = rowsOf(all, today, folded);
  for (const key of candidates) {
    if (heightOf(rows) <= height) break;
    folded.add(key);
    rows = rowsOf(all, today, folded);
  }
  return rows;
}

/** The marks that a row stands for: its own, or those that it hides. */
export function marksOf(row: TimelineRow): TimelineMark[] {
  switch (row.kind) {
    case "mark":
      return [row.mark];
    case "day":
      return row.day.marks;
    default:
      return row.days.flatMap((d) => d.marks);
  }
}

/**
 * TLN-FR-MWFH: the decisions of a mark under its title: `You merged it`. Equal
 * neighbours are one line. One decision about the project is the title already.
 */
export function deedsOf({ title, decisions = [] }: TimelineMark): { at: string; words: string }[] {
  if (decisions.length === 1 && decisions[0].words === title) return [];
  const lines: { at: string; words: string; count: number }[] = [];
  for (const decision of decisions) {
    const words = decision.words.replace(title, "it");
    const last = lines[lines.length - 1];
    if (last?.words === words) last.count += 1;
    else lines.push({ at: decision.at, words, count: 1 });
  }
  return lines.map(({ at, words, count }) => ({ at, words: count === 1 ? words : `${words}, ${count} times` }));
}

/**
 * TLN-FR-GSLE: the key of the row that the message of the instant `at` belongs to:
 * the mark of its topic on its day, else the last row before it.
 */
export function rowAt(rows: readonly TimelineRow[], at: string | null, topicId: string | null = null): string | null {
  if (rows.length === 0) return null;
  if (at === null) return rows[rows.length - 1].key;
  const time = Date.parse(at);
  const day = new Date(time).toDateString();
  const own = rows.find((r) => r.kind === "mark" && topicId !== null && r.mark.topicId === topicId && new Date(r.mark.at).toDateString() === day);
  if (own) return own.key;
  let here: string | null = null;
  for (const row of rows) {
    const start =
      row.kind === "mark"
        ? Date.parse(row.mark.at)
        : new Date(`${row.kind === "day" ? row.day.date : row.days[0].date}T00:00:00`).getTime();
    if (start <= time) here = row.key;
  }
  return here ?? rows[0].key;
}
