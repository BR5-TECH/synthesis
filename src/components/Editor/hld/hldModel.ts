/**
 * The pure model of the HLD editor (`HLE-hld-editor.md`): where each feature of
 * an HLD file stands in the text of the tab, which feature holds the caret,
 * which pending hunk changes which feature, and what the outline shows.
 *
 * The feature rule is the one of `HLI-hld-index.md` HLI-FR-MJIS and
 * HLI-FR-JZTS. The index names the features and their IDs. This module finds
 * them again in the buffer, so the outline follows each edit before a save.
 */
import { firstWord, hiddenIdOf, withoutComments } from "../../../markdown/markers";
import type { FactoryState, HldFeature, HldFile, HldGaps, HldIndex } from "../../../types";

/** Where one feature stands in the source text, as offsets. */
export interface FeatureRange {
  id: string;
  start: number;
  end: number;
}

const FENCE = /^\s*(```|~~~)/;
const HEADING = /^(#{1,6})\s+(.*)$/;
/** A list item that starts with bold text: its indent and the text. */
const LIST_TITLE = /^(\s*)(?:[-*+]|\d+[.)])\s+\*\*(.+?)\*\*/;

/** HLI-FR-MJIS, HLI-FR-PRNP: the ID of a line with this title, visible or hidden, where it is one of `ids`. */
function idOfLine(line: string, title: string, ids: ReadonlySet<string>): string | null {
  const word = firstWord(title);
  if (ids.has(word)) return word;
  const hidden = hiddenIdOf(line, title);
  return hidden !== null && ids.has(hidden) ? hidden : null;
}

/** A line that can start a feature: a titled list item, or a heading of level 3 to 6. */
export interface TitledLine {
  /** The 1-based line. */
  line: number;
  start: number;
  /** HLI-FR-OVEU: the title, less a final `.` and an ID marker. */
  title: string;
  level: number | null;
  indent: number;
}

/** HLE-FR-KWVJ: the titled lines of `source` outside code fences, in order. */
export function titledLines(source: string): TitledLine[] {
  const out: TitledLine[] = [];
  let inFence = false;
  let start = 0;
  source.split("\n").forEach((line, i) => {
    const at = start;
    start += line.length + 1;
    if (FENCE.test(line)) {
      inFence = !inFence;
      return;
    }
    if (inFence) return;
    const heading = HEADING.exec(line);
    const item = heading ? null : LIST_TITLE.exec(line);
    if (heading ? heading[1].length < 3 : !item) return;
    const text = heading ? withoutComments(heading[2]).replace(/\s+#+\s*$/, "") : item![2];
    const title = text.trim().replace(/\.$/, "").trimEnd();
    if (title === "") return;
    out.push({
      line: i + 1,
      start: at,
      title,
      level: heading ? heading[1].length : null,
      indent: item ? item[1].length : 0,
    });
  });
  return out;
}

/** A capability names its features by a code, as in `### FA: Factory`. It is no feature. */
const CAPABILITY = /^[A-Z][A-Z0-9]*:/;

/**
 * HLE-FR-KWVJ: the titled line with no feature ID that holds the text at
 * `offset`, or null. A heading over features is a capability and takes no ID.
 */
export function titledLineAt(source: string, offset: number, ids: ReadonlySet<string>): TitledLine | null {
  const lines = source.split("\n");
  const at = lineOf(source, offset);
  const own = lines[at - 1] ?? "";
  const ownIndent = own.length - own.trimStart().length;
  const ranges = featureRanges(source, ids);
  const before = titledLines(source).filter((t) => t.line <= at);
  for (const titled of before.reverse()) {
    if (titled.level === null) {
      // The text stands in the item when the item starts on this line, or when
      // each line down to it is empty or is under the item.
      const holds =
        titled.line === at ||
        (ownIndent > titled.indent &&
          lines.slice(titled.line, at).every((l) => l.trim() === "" || l.length - l.trimStart().length > titled.indent));
      if (holds) return titled;
      continue;
    }
    const end = lines.findIndex((l, i) => i >= titled.line && (HEADING.exec(l)?.[1].length ?? 7) <= titled.level!);
    const stop = end < 0 ? source.length : lines.slice(0, end).join("\n").length;
    const holdsFeature = ranges.some((r) => r.start >= titled.start && r.start < stop);
    return holdsFeature || CAPABILITY.test(titled.title) ? null : titled;
  }
  return null;
}

/**
 * HLI-FR-MJIS / HLI-FR-JZTS: the range of each feature of `ids` in `source`.
 * A heading feature ends at the next heading of the same or a higher level. A
 * list feature ends at the next line that is not indented under it, or at the
 * next heading. A fenced code block holds no feature.
 */
export function featureRanges(source: string, ids: ReadonlySet<string>): FeatureRange[] {
  const ranges: FeatureRange[] = [];
  let open: { id: string; start: number; level: number | null; indent: number } | null = null;
  let inFence = false;
  let offset = 0;
  const close = (at: number) => {
    if (open) ranges.push({ id: open.id, start: open.start, end: at });
    open = null;
  };
  for (const line of source.split("\n")) {
    const lineStart = offset;
    offset += line.length + 1;
    if (FENCE.test(line)) {
      inFence = !inFence;
      continue;
    }
    if (inFence) continue;
    const heading = HEADING.exec(line);
    if (heading) {
      const level = heading[1].length;
      const current = open as { level: number | null } | null;
      if (current && (current.level === null || level <= current.level)) close(lineStart);
      const id = level >= 3 ? idOfLine(line, heading[2], ids) : null;
      if (id) {
        close(lineStart);
        open = { id, start: lineStart, level, indent: 0 };
      }
      continue;
    }
    const item = LIST_TITLE.exec(line);
    const itemId = item ? idOfLine(line, item[2], ids) : null;
    const held = open as { level: number | null; indent: number } | null;
    if (held && held.level === null && line.trim() !== "") {
      const indent = line.length - line.trimStart().length;
      if (indent <= held.indent) close(lineStart);
    }
    if (itemId && item) {
      close(lineStart);
      open = { id: itemId, start: lineStart, level: null, indent: item[1].length };
    }
  }
  close(source.length);
  return ranges;
}

/** HLE-FR-PNUW: the feature whose text holds `offset`, or null. */
export function featureAt(ranges: readonly FeatureRange[], offset: number): string | null {
  return ranges.find((r) => offset >= r.start && offset < r.end)?.id ?? null;
}

/** The line, counted from 1, of `offset`. */
export function lineOf(source: string, offset: number): number {
  let line = 1;
  for (let i = 0; i < offset && i < source.length; i += 1) if (source[i] === "\n") line += 1;
  return line;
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

/** HLE-FR-NYCS: the pending hunks that change each feature, in review order. */
export function hunksByFeature(
  source: string,
  ranges: readonly FeatureRange[],
  hunks: readonly HunkPlace[],
): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const hunk of hunks) {
    if (!isPendingHunk(hunk)) continue;
    const id = featureAt(ranges, hunkOffset(source, hunk));
    if (id) out.set(id, [...(out.get(id) ?? []), hunk.id]);
  }
  return out;
}

/** HLE-FR-RVOZ: the state dot of a feature. */
export type FeatureDot = "ok" | "live" | null;

/** HLE-FR-RVOZ: `live` where a run of a citing item is active, `ok` where an approved item cites it. */
export function featureDot(state: FactoryState | null, featureId: string): FeatureDot {
  if (!state) return null;
  const citing = state.items.filter((i) => i.hld.includes(featureId));
  if (citing.some((i) => i.status === "running")) return "live";
  if (citing.some((i) => i.approval === "approved")) return "ok";
  return null;
}

/** HLE-FR-RVOZ: the gap badges of a feature, from `load_hld_gaps`. */
export function gapBadges(gaps: HldGaps | null, featureId: string): ("no plan" | "changed")[] {
  if (!gaps) return [];
  const out: ("no plan" | "changed")[] = [];
  if (gaps.unplanned.includes(featureId)) out.push("no plan");
  if (gaps.changedSincePlanned.some((c) => c.featureId === featureId)) out.push("changed");
  return out;
}

/** HLE-FR-RVOZ: a feature with no plan item that a specification states. It is no gap. */
export function isSpecified(gaps: HldGaps | null, featureId: string): boolean {
  return gaps?.specified.includes(featureId) ?? false;
}

/** One capability of the outline, with its features in file order. */
export interface OutlineCapability {
  name: string | null;
  features: HldFeature[];
}

/**
 * HLE-FR-WXMB / HLE-FR-ESMW: the capabilities of a file in file order. With
 * the Gaps filter on, only the features with a gap badge, and their
 * capabilities.
 */
export function outlineOf(file: HldFile, gaps: HldGaps | null, gapsOnly: boolean): OutlineCapability[] {
  const out: OutlineCapability[] = [];
  for (const feature of file.features) {
    if (gapsOnly && gapBadges(gaps, feature.id).length === 0) continue;
    const last = out[out.length - 1];
    if (last && last.name === feature.capability) last.features.push(feature);
    else out.push({ name: feature.capability, features: [feature] });
  }
  return out;
}

/** HLE-FR-NKEA: the other places of a duplicated ID, for the tooltip of a copy. */
export function duplicatesOf(index: HldIndex, featureId: string, path: string, line: number): string[] {
  const places: { path: string; line: number }[] = [];
  for (const file of index.files) {
    for (const feature of file.features) {
      if (feature.id === featureId) places.push({ path: file.path, line: feature.line });
    }
  }
  for (const dup of index.duplicates) if (dup.id === featureId) places.push({ path: dup.path, line: dup.line });
  if (places.length < 2) return [];
  return places.filter((p) => !(p.path === path && p.line === line)).map((p) => `${p.path}:${p.line}`);
}

/** HLE-FR-MJHZ: the count of the unplanned features of the project. */
export function unplannedCount(gaps: HldGaps | null): number {
  return gaps?.unplanned.length ?? 0;
}

/** The file name of a project-relative path. */
export function fileName(path: string): string {
  return path.split("/").pop() ?? path;
}

/** HLE-FR-RKBB: the draft text that names the selected features. */
export function decomposeDraft(featureIds: readonly string[], path: string): string {
  if (featureIds.length === 0) return `Propose the roadmap items for the features of ${fileName(path)} that are not planned.`;
  return `Propose the roadmap items for ${featureIds.join(", ")} of ${fileName(path)}.`;
}

/** HLE-FR-UDGS: the draft text that asks for a gap analysis of the selected feature, or of the file. */
export function analyzeDraft(featureId: string | null, path: string): string {
  const scope = featureId ? `${featureId} of ${fileName(path)}` : fileName(path);
  return `Make a gap analysis of ${scope} against the specifications and the plan.`;
}

/** HLE-FR-BUSC: the line of the action chip of a hunk that changes a cited feature. */
export function citedNote(state: FactoryState | null, featureId: string | null): string | null {
  if (!state || !featureId) return null;
  const count = state.items.filter((i) => i.hld.includes(featureId) && i.status !== "dropped").length;
  if (count === 0) return null;
  return `${count} plan ${count === 1 ? "item cites" : "items cite"} ${featureId}. After you accept, they show as changed since planned.`;
}
