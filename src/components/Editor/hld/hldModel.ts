/**
 * The pure model of the HLD editor (`HLE-hld-editor.md`): where each HLD part of
 * the index stands in the text of the tab, which part holds the caret, and the
 * texts that the editor makes.
 *
 * The index names the parts (`HLI-hld-index.md`). This module finds them again
 * in the buffer, so the selection follows each edit before a save. A part is
 * found by its requirement ID, else by its title, in file order.
 */
import { isRequirementId, normalizedName } from "../../../state/hldLinks";
import type { HldFile, HldGaps, HldIndex, HldPart } from "../../../types";
import { plainHeadingText } from "../outline";

/** A place of a text that can start a part, as offsets of an editing surface. */
export interface PartCandidate {
  signature: string;
  start: number;
  end: number;
}

/** Where one part of the index stands. */
export interface PartRange {
  key: string;
  start: number;
  end: number;
}

/** HLI-FR-MCVE: the requirement ID that starts `text`, bare or in marks, or null. */
export function leadingId(text: string): string | null {
  const body = text.trimStart().replace(/^[*_`[(]+/, "");
  const token = (/^[A-Za-z0-9.-]*/.exec(body)?.[0] ?? "").replace(/[.-]+$/, "");
  return isRequirementId(token) ? token : null;
}

/** The signature of a heading (`h`) or of a block (`b`) with a requirement ID or a title. */
export function signatureOf(heading: boolean, id: string | null, title: string): string {
  return `${heading ? "h" : "b"}:${id ?? normalizedName(title)}`;
}

/**
 * HLI-FR-QYDF: the range of each part among `candidates`. Parts with the same
 * signature take the candidates in file order.
 */
export function partRanges(candidates: readonly PartCandidate[], parts: readonly HldPart[]): PartRange[] {
  const waiting = new Map<string, HldPart[]>();
  for (const part of parts) {
    const signature = signatureOf(part.level !== null, part.requirementId, plainHeadingText(part.title));
    const queue = waiting.get(signature);
    if (queue) queue.push(part);
    else waiting.set(signature, [part]);
  }
  const out: PartRange[] = [];
  for (const { signature, start, end } of candidates) {
    const part = waiting.get(signature)?.shift();
    if (part) out.push({ key: part.key, start, end });
  }
  return out;
}

/** HLE-FR-PNUW: the parts that hold `offset`, the innermost first. */
export function partsAt(ranges: readonly PartRange[], offset: number): PartRange[] {
  return ranges.filter((r) => offset >= r.start && offset < r.end).sort((a, b) => b.start - a.start);
}

type Block = "heading" | "item" | "row" | "paragraph";

const MARKER = /\s*<!--\s*id:\s*(\S+?)\s*-->/;
const HEADING = /^ {0,3}(#{1,6})(?:[ \t]+(.*?))?[ \t]*$/;
const LIST_ITEM = /^\s*(?:[-*+]|\d{1,9}[.)])[ \t]+(.*)$/;
const BOLD = /^\*\*(.+?)\*\*/;
const FENCE = /^ {0,3}(`{3,}|~{3,})/;

const indentOf = (line: string) => (/^[ \t]*/.exec(line)?.[0] ?? "").replace(/\t/g, "    ").length;

/** HLI-FR-JZTS: whether each line is a fence or inside a fenced code block. */
function fencedLines(lines: readonly string[]): boolean[] {
  let open: string | null = null;
  return lines.map((line) => {
    const fence = FENCE.exec(line)?.[1] ?? null;
    if (open === null) {
      open = fence;
      return fence !== null;
    }
    if (fence !== null && fence[0] === open[0] && fence.length >= open.length && line.trim() === fence) open = null;
    return true;
  });
}

interface Start {
  signature: string;
  block: Block;
  level: number;
}

/** The part that `line` can start. `afterBlank` says that a paragraph can start here. */
function startOf(line: string, afterBlank: boolean): Start | null {
  const marker = MARKER.exec(line)?.[1] ?? null;
  const plain = line.replace(MARKER, "");
  const heading = HEADING.exec(plain);
  if (heading) {
    const text = (heading[2] ?? "").replace(/[ \t]*#+$/, "");
    const id = leadingId(text) ?? marker;
    const title = plainHeadingText(text);
    return id === null && title === ""
      ? null
      : { signature: signatureOf(true, id, title), block: "heading", level: heading[1].length };
  }
  const item = LIST_ITEM.exec(plain);
  if (item) {
    const bold = BOLD.exec(item[1])?.[1] ?? null;
    const id = leadingId(item[1]) ?? (bold === null ? null : marker);
    if (id === null && bold === null) return null;
    return { signature: signatureOf(false, id, plainHeadingText(bold ?? "")), block: "item", level: 0 };
  }
  const trimmed = plain.trimStart();
  const row = trimmed.startsWith("|");
  if (!row && !afterBlank && !trimmed.startsWith("*") && !trimmed.startsWith("[")) return null;
  const id = leadingId(row ? trimmed.slice(1) : trimmed);
  return id === null ? null : { signature: signatureOf(false, id, ""), block: row ? "row" : "paragraph", level: 0 };
}

/** HLI-FR-ZKQA, HLI-FR-WPTD: the places of `source` that can start a part, with their extent. */
export function sourceCandidates(source: string): PartCandidate[] {
  const lines = source.split("\n").map((l) => l.replace(/\r$/, ""));
  const offsets = [0];
  for (const line of source.split("\n")) offsets.push(offsets[offsets.length - 1] + line.length + 1);
  const fenced = fencedLines(lines);
  const headingLevel = (at: number) => (fenced[at] ? null : (HEADING.exec(lines[at])?.[1].length ?? null));
  const starts: (Start & { at: number })[] = [];
  let afterBlank = true;
  lines.forEach((line, at) => {
    if (fenced[at]) {
      afterBlank = true;
      return;
    }
    const start = startOf(line, afterBlank);
    if (start) starts.push({ ...start, at });
    afterBlank = start ? start.block === "heading" : line.trim() === "" || headingLevel(at) !== null;
  });
  const begins = new Set(starts.map((s) => s.at));
  return starts.map(({ signature, block, level, at }) => {
    let end = at + 1;
    for (; end < lines.length; end += 1) {
      const next = lines[end];
      const stop =
        block === "row" ||
        (block === "heading" && (headingLevel(end) ?? 7) <= level) ||
        (block === "item" && (headingLevel(end) !== null || (next.trim() !== "" && indentOf(next) <= indentOf(lines[at])))) ||
        (block === "paragraph" && (headingLevel(end) !== null || next.trim() === "" || LIST_ITEM.test(next) || begins.has(end)));
      if (stop) break;
    }
    while (end > at + 1 && lines[end - 1].trim() === "") end -= 1;
    return { signature, start: offsets[at], end: offsets[end] };
  });
}

/** HLI-FR-DNWK: the part that `name` matches: its name, its title where one part alone has it, or `<section> > <title>`. */
export function findPart(index: HldIndex, name: string): { file: HldFile; part: HldPart } | null {
  const wanted = normalizedName(name);
  const all = index.files.flatMap((file) => file.parts.map((part) => ({ file, part })));
  const exact = all.find((e) => normalizedName(e.part.key) === wanted);
  if (exact) return exact;
  const titled = all.filter((e) => normalizedName(e.part.title) === wanted);
  if (titled.length === 1) return titled[0];
  const inSection = ({ part }: (typeof all)[number]) =>
    part.section !== null && normalizedName(`${part.section} > ${part.title}`) === wanted;
  return all.find(inSection) ?? null;
}

/** The plan items that link the part `name`, from `load_hld_gaps`. */
export function linkedItems(gaps: HldGaps | null, name: string): string[] {
  const wanted = normalizedName(name);
  return gaps?.linked.find((l) => normalizedName(l.featureId) === wanted)?.itemIds ?? [];
}

/** The words that name a part: a requirement ID takes its title after it. */
export function partLabel(part: HldPart): string {
  return part.requirementId === part.key && part.title !== part.key ? `${part.key} ${part.title}` : part.key;
}

/** The part of a hunk that the model reads. */
export interface HunkPlace {
  id: string;
  state: string;
  before: string;
  lead: string;
  hint: number;
  lost: boolean;
}

/** The occurrence of `needle` in `source` nearest to `hint`, or -1. */
function nearest(source: string, needle: string, hint: number): number {
  if (needle === "") return -1;
  let best = -1;
  for (let at = source.indexOf(needle); at !== -1; at = source.indexOf(needle, at + 1)) {
    if (best === -1 || Math.abs(at - hint) < Math.abs(best - hint)) best = at;
  }
  return best;
}

/** Where a hunk applies in `source`: its removed text, else the text before it, else its hint. */
export function hunkOffset(source: string, hunk: HunkPlace): number {
  const removed = nearest(source, hunk.before, hunk.hint);
  if (removed !== -1) return removed;
  const lead = nearest(source, hunk.lead, hunk.hint - hunk.lead.length);
  if (lead !== -1) return lead + hunk.lead.length;
  return Math.min(Math.max(hunk.hint, 0), source.length);
}

/** A hunk that waits for a decision. */
export function isPendingHunk(hunk: HunkPlace): boolean {
  return !hunk.lost && (hunk.state === "pending" || hunk.state === "discussing");
}

/**
 * HLE-FR-BUSC: the line of the action chip of one hunk. It names the innermost
 * part around the hunk that plan items link.
 */
export function linkNote(source: string, ranges: readonly PartRange[], gaps: HldGaps | null, hunk: HunkPlace): string | null {
  if (!isPendingHunk(hunk)) return null;
  for (const { key } of partsAt(ranges, hunkOffset(source, hunk))) {
    const count = linkedItems(gaps, key).length;
    if (count === 1) return `1 plan item links ${key}. After you accept, it shows as changed.`;
    if (count > 1) return `${count} plan items link ${key}. After you accept, they show as changed.`;
  }
  return null;
}

/** The file name of a project-relative path. */
export function fileName(path: string): string {
  return path.split("/").pop() ?? path;
}

/** HLE-FR-RKBB: the draft text that names the selected part. */
export function decomposeDraft(part: string | null, path: string): string {
  return part
    ? `Propose the roadmap items for ${part} of ${fileName(path)}.`
    : `Propose the roadmap items for the gaps of ${fileName(path)}.`;
}

/** HLE-FR-UDGS: the draft text that asks for a check of the selected part, or of the file. */
export function analyzeDraft(part: string | null, path: string): string {
  const scope = part ? `${part} of ${fileName(path)}` : fileName(path);
  return `Make a gap analysis of ${scope} against the specifications and the plan.`;
}
