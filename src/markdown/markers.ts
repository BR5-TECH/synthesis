/**
 * The Markdown markers that HTML comments carry (EDT-FR-QALB, EDT-FR-XPMC,
 * EDT-FR-UYPS, EDT-FR-CJCF).
 *
 * Markdown has no syntax for vertical space or for alignment, so the author
 * writes both as HTML comments and the file stays valid Markdown. This module
 * is the one grammar for them. The WYSIWYG surface, the static block parser of
 * the Diff tab and of the Document tab, and their renderers all read a line
 * with it, so a marker means the same thing on each rich surface.
 *
 * It is pure: it reads text and gives back what the text means. It never
 * interprets comment text as HTML (EDT-FR-KMAR).
 */

/** EDT-FR-QALB: the four levels of a vertical break. V1 is the biggest. */
export type BreakLevel = 1 | 2 | 3 | 4;

/** EDT-FR-XPMC: the alignments a marker can set. Left has no marker. */
export type MarkerAlignment = "center" | "right";

/** EDT-FR-GVJM: the alignment of a block, `null` being the default left. */
export type BlockAlignment = MarkerAlignment | null;

/** EDT-FR-CSKH: the height of each spacer, in body line heights. */
export const BREAK_LINE_HEIGHTS: Record<BreakLevel, number> = {
  1: 16,
  2: 10,
  3: 6,
  4: 3,
};

export const BREAK_LEVELS: readonly BreakLevel[] = [1, 2, 3, 4];

/** What one line of Markdown is, when it is a marker. */
export type MarkerLine =
  | { kind: "break"; level: BreakLevel }
  | { kind: "align"; value: MarkerAlignment };

// EDT-FR-QALB / EDT-FR-XPMC: up to three spaces of indent, as a CommonMark
// HTML block allows, spaces or tabs inside the comment, and nothing after it
// but white space. Case is significant: the canonical form is lowercase.
// A carriage return at the end of a CRLF line is white space too.
const BREAK_RE = /^ {0,3}<!--[ \t]*(%+)[ \t]*-->[ \t\r]*$/;
const ALIGN_RE = /^ {0,3}<!--[ \t]*(center|right)[ \t]*-->[ \t\r]*$/;

/**
 * One line of text without its comments. A comment that does not end on the line
 * stays. The answer is plain text and no safe HTML: a caller never renders it as
 * markup (EDT-FR-KMAR).
 */
export function withoutComments(line: string): string {
  let out = "";
  let at = 0;
  for (;;) {
    const open = line.indexOf("<!--", at);
    const close = open < 0 ? -1 : line.indexOf("-->", open + 4);
    if (close < 0) return out + line.slice(at);
    out += line.slice(at, open);
    at = close + 3;
  }
}

/** EDT-FR-QALB: five or more `%` is V4. */
function levelOf(percents: number): BreakLevel {
  return Math.min(Math.max(percents, 1), 4) as BreakLevel;
}

/**
 * EDT-FR-QALB, EDT-FR-XPMC: what a single line means, or `null` when it is not
 * a break and not an alignment marker. The caller decides whether the line
 * stands at the top level (EDT-FR-ANTD).
 */
export function classifyMarkerLine(line: string): MarkerLine | null {
  const brk = BREAK_RE.exec(line);
  if (brk) return { kind: "break", level: levelOf(brk[1].length) };
  const align = ALIGN_RE.exec(line);
  if (align) return { kind: "align", value: align[1] as MarkerAlignment };
  return null;
}

/** EDT-FR-OZPO: the canonical spelling of a break of `level`. */
export function canonicalBreak(level: BreakLevel): string {
  return `<!-- ${"%".repeat(level)} -->`;
}

/** EDT-FR-OZPO: the canonical spelling of an alignment marker. */
export function canonicalAlign(value: MarkerAlignment): string {
  return `<!-- ${value} -->`;
}

/** EDT-FR-XKTS / EDT-FR-HDCZ: the accessible name of a break of `level`. */
export function breakLabel(level: BreakLevel): string {
  return `Vertical break V${level}`;
}

/** EDT-FR-UYPS: the accessible name of a chip. */
export const COMMENT_CHIP_LABEL = "HTML comment";

/**
 * EDT-FR-UYPS / EDT-FR-KMAR: where the HTML comment that is open at `from`
 * ends, or `null`. HTML ends a comment at `-->` and also at `--!>`, so both
 * close it here: a chip never holds text that a browser shows outside the
 * comment. `end` is the index after the close.
 */
export function findCommentClose(text: string, from: number): { at: number; end: number } | null {
  const plain = text.indexOf("-->", from);
  const bang = text.indexOf("--!>", from);
  if (plain === -1 && bang === -1) return null;
  if (bang === -1 || (plain !== -1 && plain < bang)) return { at: plain, end: plain + 3 };
  return { at: bang, end: bang + 4 };
}

/** HLI-FR-MJIS: one token with no space that holds a `-` and a digit. */
export function isFeatureId(token: string): boolean {
  return /^\S+$/.test(token) && token.includes("-") && /[0-9]/.test(token);
}

/** The first word of a text. */
export function firstWord(text: string): string {
  return text.trimStart().split(/\s+/, 1)[0] ?? "";
}

/** HLI-FR-PRNP / EDT-FR-CJCF: the ID that an ID marker holds, or null. */
export function idOfMarker(raw: string): string | null {
  const id = /^<!--\s*id:\s*(\S+)\s*-->$/.exec(raw)?.[1] ?? null;
  return id !== null && isFeatureId(id) ? id : null;
}

/**
 * HLI-FR-PRNP, HLI-FR-TWFI: the feature ID that a line of Markdown hides. A
 * line whose title starts with a visible ID hides none.
 */
export function hiddenIdOf(line: string, title: string): string | null {
  if (isFeatureId(firstWord(title)) && firstWord(title) !== title.trim()) return null;
  for (const [raw] of line.matchAll(/<!--[\s\S]*?-->/g)) {
    const id = idOfMarker(raw);
    if (id) return id;
  }
  return null;
}

/** A line that starts an HTML comment, after an indent of up to 3 spaces. */
export function startsComment(line: string): boolean {
  return /^ {0,3}<!--/.test(line);
}

/**
 * EDT-FR-UYPS: the HTML comment that starts at `lines[start]` and stands as a
 * block of its own, or `null`.
 *
 * The comment opens at the start of the line and ends at the first `-->` after
 * its `<!--`, on that line or on a later one. Only white space may follow the
 * close on its line, else the comment is inline text of a paragraph. A comment
 * that never closes is not a comment. `end` is the index after its last line.
 */
export function scanBlockComment(
  lines: readonly string[],
  start: number,
): { end: number; raw: string } | null {
  const first = lines[start];
  if (first === undefined || !startsComment(first)) return null;
  const open = first.indexOf("<!--");
  const body: string[] = [];
  for (let i = start; i < lines.length; i++) {
    const line = lines[i];
    const from = i === start ? open + 4 : 0;
    const close = findCommentClose(line, from);
    body.push(i === start ? line.slice(open) : line);
    if (!close) continue;
    if (line.slice(close.end).trim() !== "") return null;
    body[body.length - 1] = i === start ? line.slice(open, close.end) : line.slice(0, close.end);
    return { end: i + 1, raw: body.join("\n") };
  }
  return null;
}

/**
 * EDT-FR-UYPS: split inline text into prose and the comments inside it, in
 * order. A `<!--` with no `-->` after it is prose.
 */
export function splitInlineComments(
  text: string,
): Array<{ kind: "text"; text: string } | { kind: "comment"; raw: string }> {
  const out: Array<{ kind: "text"; text: string } | { kind: "comment"; raw: string }> = [];
  let at = 0;
  while (at < text.length) {
    const open = text.indexOf("<!--", at);
    if (open === -1) break;
    const close = findCommentClose(text, open + 4);
    if (!close) break;
    if (open > at) out.push({ kind: "text", text: text.slice(at, open) });
    out.push({ kind: "comment", raw: text.slice(open, close.end) });
    at = close.end;
  }
  if (at < text.length) out.push({ kind: "text", text: text.slice(at) });
  return out;
}

/**
 * EDT-FR-IGZL: the text a chip tooltip shows, which is the comment text
 * without its `<!--` and `-->` (or `--!>`) delimiters, with its line breaks
 * kept.
 */
export function commentText(raw: string): string {
  const lines = raw.replace(/^<!--/, "").replace(/--!?>$/, "").split("\n");
  while (lines.length > 0 && lines[0].trim() === "") lines.shift();
  while (lines.length > 0 && lines[lines.length - 1].trim() === "") lines.pop();
  // The first line follows `<!--` on its own line, so its indent is not the
  // indent of the block; only the lines after it share one.
  const indents = lines
    .slice(1)
    .filter((line) => line.trim() !== "")
    .map((line) => /^[ \t]*/.exec(line)![0].length);
  const common = indents.length > 0 ? Math.min(...indents) : 0;
  return lines
    .map((line, i) => (i === 0 ? line.trim() : line.slice(common).trimEnd()))
    .join("\n")
    .trim();
}
