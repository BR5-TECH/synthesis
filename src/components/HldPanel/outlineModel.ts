/**
 * The outline of the HLD panel (`HPN-hld-panel.md`), as pure functions: the
 * rows of a document, its name, the filter, and the marked heading.
 */
import type { HldFile } from "../../types";
import { fileName, leadingId, type PartRange } from "../Editor/hld/hldModel";
import { plainHeadingText, type OutlineEntry } from "../Editor/outline";

export interface HeadingRow {
  level: number;
  text: string;
  /** The name of the part of the heading, or null. */
  part: string | null;
  /** The heading in the buffer of the active Editor tab, or null for a heading of the index. */
  entry: OutlineEntry | null;
}

/** A row that the list shows. */
export interface ShownRow extends HeadingRow {
  /** HPN-FR-PYVQ: a heading that stands above a match and is no match itself. */
  muted: boolean;
}

export interface HldDocument {
  path: string;
  missing: boolean;
  /** HPN-FR-XROK: what the panel calls the document. */
  name: string;
  /** HPN-FR-XROK: whether another document has the same name. */
  ambiguous: boolean;
  /** The heading that gives the name, or null where the name is the file name. */
  title: HeadingRow | null;
  /** Each heading in document order, the title included. */
  rows: HeadingRow[];
}

const offsetOf = (entry: OutlineEntry) => (entry.target.kind === "rich" ? entry.target.pos : entry.target.offset);

/** HPN-FR-WXMB: the headings of the buffer. A heading with no text is not listed (EDT-FR-QWZN). */
export function bufferRows(entries: readonly OutlineEntry[], ranges: readonly PartRange[]): HeadingRow[] {
  const partAt = new Map(ranges.map((r) => [r.start, r.key]));
  return entries
    .filter((entry) => entry.text.trim() !== "")
    .map((entry) => ({ level: entry.level, text: entry.text, part: partAt.get(offsetOf(entry)) ?? null, entry }));
}

/** HPN-FR-WXMB: the headings of a file that no Editor tab shows, from the index. */
export function indexRows(file: HldFile): HeadingRow[] {
  return file.parts.flatMap((part) => {
    if (part.level === null) return [];
    const title = plainHeadingText(part.title);
    const id = part.requirementId;
    return [{ level: part.level, text: id && id !== title ? `${id} ${title}` : title, part: part.key, entry: null }];
  });
}

/** HPN-FR-XROK: the documents with their names. `live` holds the rows of the document in the active Editor tab. */
export function hldDocuments(files: readonly HldFile[], live: { path: string; rows: HeadingRow[] } | null): HldDocument[] {
  const named = files.map((file) => {
    const rows = live?.path === file.path ? live.rows : indexRows(file);
    const title = rows.find((row) => row.level === 1) ?? null;
    return { path: file.path, missing: file.missing, name: title?.text ?? fileName(file.path), title, rows };
  });
  const uses = new Map<string, number>();
  for (const { name } of named) uses.set(name, (uses.get(name) ?? 0) + 1);
  return named.map((doc) => ({ ...doc, ambiguous: uses.get(doc.name)! > 1 }));
}

/** The typed text as the filters compare it. */
export const needleOf = (text: string): string => text.trim().toLowerCase();

/** HPN-FR-PYVQ: the headings that match, with the headings above each one. */
export function filteredRows(rows: readonly HeadingRow[], needle: string): ShownRow[] {
  if (needle === "") return rows.map((row) => ({ ...row, muted: false }));
  const out: ShownRow[] = [];
  // The headings above the current one that are not in `out`.
  let above: HeadingRow[] = [];
  let open: HeadingRow[] = [];
  for (const row of rows) {
    while (open.length > 0 && open[open.length - 1].level >= row.level) open.pop();
    above = above.filter((r) => open.includes(r));
    if (row.text.toLowerCase().includes(needle)) {
      out.push(...above.map((r) => ({ ...r, muted: true })), { ...row, muted: false });
      above = [];
    } else above.push(row);
    open = [...open, row];
  }
  return out;
}

/** HPN-FR-ZHWE: the last heading at or before the start of the selected part, or null. */
export function markedRow(rows: readonly HeadingRow[], ranges: readonly PartRange[], selected: string | null): OutlineEntry | null {
  const start = selected === null ? undefined : ranges.find((r) => r.key === selected)?.start;
  if (start === undefined) return null;
  return rows.reduce<OutlineEntry | null>((held, { entry }) => (entry && offsetOf(entry) <= start ? entry : held), null);
}

/** A heading text, divided where a requirement ID starts it. */
export function idAndText(text: string): { id: string | null; rest: string } {
  const id = leadingId(text);
  return id && text.startsWith(id) ? { id, rest: text.slice(id.length) } : { id: null, rest: text };
}
