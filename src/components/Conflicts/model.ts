/**
 * The words of the conflict panel (`CFP-conflict-panel.md`): the question of each
 * piece, its place, its values, and its buttons, and the table of the views. Pure.
 */
import type { Conflict, ConflictList, ConflictPlanEntry, ConflictUnit, ConflictVersion } from "../../types";
import { isOpen } from "../../state/conflicts";
import { settingName } from "../../state/settingNames";

/** CFP-FR-YKPU: the views. `fallback` shows each piece that no other one knows. */
export type ConflictViewKind = "value" | "date" | "tree" | "links" | "presence" | "text" | "image" | "edits" | "fallback";

const isDate = (value: unknown): value is string => typeof value === "string" && /^\d{4}-\d{2}-\d{2}$/.test(value);

/** CFP-FR-YKPU: which view shows a conflict. */
export function viewOf({ unit, piece, inUse, waiting }: Conflict): ConflictViewKind {
  switch (piece.kind) {
    case "value":
      return isDate(inUse.value) || isDate(waiting.value) ? "date" : "value";
    case "text":
      return "text";
    case "place":
      return unit.kind === "plan" ? "tree" : "value";
    case "presence":
      return "presence";
    case "links":
      return "links";
    case "image":
      return "image";
    case "edits":
      return "edits";
    default:
      return "fallback";
  }
}

const KIND_WORDS: Record<ConflictPlanEntry["kind"], string> = {
  milestone: "milestone",
  epic: "epic",
  feature: "feature",
  task: "task",
  defect: "defect",
};

const TYPE_WORDS: Record<string, string> = {
  doc: "Document",
  spec: "Specification",
  prompt: "Prompt",
  skill: "Skill",
  agent: "Agent",
  flow: "Flow",
  architecture: "Architecture",
  instructions: "Instructions",
  scenario: "Scenario",
  scratchpad: "Scratchpad",
};

/** The first name, for a button. */
export const shortName = (name: string): string => name.trim().split(/\s+/)[0] || "Somebody";

export const whoOf = (version: ConflictVersion): string => (version.you ? "You" : version.by || "Somebody");

/** The other persons of some conflicts, each one time. */
export function othersOf(conflicts: readonly Conflict[]): string[] {
  const names = conflicts.flatMap((c) => [c.inUse, c.waiting]).filter((v) => !v.you && v.by !== "").map((v) => v.by);
  return [...new Set(names)];
}

/** CFP-FR-REKF: the header of the panel. */
export function headOf(list: ConflictList | null): string {
  const all = list?.conflicts ?? [];
  const open = all.filter(isOpen);
  if (open.length === 0) return "No conflicts left";
  if (open.length < all.length) return `${open.length} of ${all.length} conflicts ${open.length === 1 ? "is" : "are"} left`;
  const others = othersOf(open);
  const count = open.length === 1 ? "1 conflict" : `${open.length} conflicts`;
  return others.length === 1 ? `${count} with ${shortName(others[0])}` : count;
}

interface PlanItem {
  id: string;
  kind: string;
  name: string;
  parentId?: string;
  due?: string;
}

const asItem = (value: unknown): PlanItem | null =>
  value && typeof value === "object" && "name" in value ? (value as PlanItem) : null;

/** The plan item that a conflict is about, also one that is gone. */
export function itemOf(conflict: Conflict, plan: readonly ConflictPlanEntry[]): PlanItem | null {
  if (conflict.unit.kind !== "plan" || conflict.piece.key[0] !== "items") return null;
  const found = plan.find((item) => item.id === conflict.piece.key[1]);
  return found ?? asItem(conflict.inUse.value) ?? asItem(conflict.waiting.value) ?? null;
}

const nameIn = (plan: readonly ConflictPlanEntry[], id: unknown): string | null =>
  typeof id === "string" ? (plan.find((item) => item.id === id)?.name ?? id) : null;

/** The day in the words of the reader, with the year only where it is another one. */
export function dayWords(iso: string, now = new Date(), month: "long" | "short" = "long"): string {
  const [year, at, day] = iso.split("-").map(Number);
  const date = new Date(year, at - 1, day);
  if (Number.isNaN(date.getTime())) return iso;
  const withYear = year !== now.getFullYear();
  return date.toLocaleDateString("en-GB", { day: "numeric", month, ...(withYear ? { year: "numeric" } : {}) });
}

const plural = (count: number, one: string) => `${count} ${one}${count === 1 ? "" : "s"}`;

/** A time limit in milliseconds, in the largest unit that fits. */
function limitWords(ms: number): string {
  if (ms % 3_600_000 === 0) return plural(ms / 3_600_000, "hour");
  if (ms % 60_000 === 0) return plural(ms / 60_000, "minute");
  return plural(ms / 1000, "second");
}

/** CFR-FR-RHDC: the two decisions of the author for a part of the HLD. */
const HLD_DECISION_WORDS: Record<string, string> = { no_ticket: "No ticket", gap: "A gap" };

/** A value in words. */
export function valueWords(conflict: Conflict, value: unknown, plan: readonly ConflictPlanEntry[] = []): string {
  const key = conflict.piece.key[conflict.piece.key.length - 1] ?? "";
  if (value === null || value === undefined) return conflict.piece.kind === "place" ? "Outside each other item" : "Not set";
  if (value === "") return conflict.piece.kind === "place" ? "Outside each folder" : "Empty";
  if (key === "parentId") return nameIn(plan, value) ?? String(value);
  if (conflict.unit.kind === "file_type" && key === "type") return TYPE_WORDS[String(value)] ?? String(value);
  if (conflict.unit.kind === "hld") return HLD_DECISION_WORDS[String(value)] ?? String(value);
  if (conflict.unit.kind === "task" && key === "status") return value === "graduated" ? "Implemented" : capital(String(value));
  if (isDate(value)) return dayWords(value);
  if (typeof value === "boolean") return value ? "On" : "Off";
  if (typeof value === "number" && key.endsWith("Ms")) return limitWords(value);
  if (Array.isArray(value)) return value.length === 0 ? "None" : value.map((entry) => plainWords(entry)).join(", ");
  return plainWords(value);
}

const plainWords = (value: unknown): string => {
  if (typeof value === "object" && value !== null) {
    return Object.entries(value).map(([key, entry]) => `${key}: ${plainWords(entry)}`).join(", ");
  }
  return String(value);
};

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** The file type conflict names its file in the key: `assignments`, the path, `type`. */
const typedFile = (conflict: Conflict): string => conflict.piece.key[1] ?? conflict.unit.path;

const FIELD_QUESTIONS: Record<string, (name: string) => string> = {
  due: (name) => `When is ${name} due?`,
  release: (name) => `Which release has ${name}?`,
  priority: (name) => `How important is ${name}?`,
  name: () => "Which name is right?",
  parentId: (name) => `Where does ${name} belong?`,
  draftId: (name) => `Which text does ${name} have?`,
};

const AGENT_FIELDS: Record<string, string> = {
  nickname: "nickname",
  title: "title",
  modelId: "model",
  voice: "voice",
};

function samePassage(conflict: Conflict): string {
  const other = [conflict.inUse, conflict.waiting].find((v) => !v.you);
  return `You and ${shortName(other?.by ?? "")} changed the same ${conflict.piece.passage ? "passage" : "text"}`;
}

/** CFP-FR-FNXT: the question of a conflict. */
export function questionOf(conflict: Conflict, plan: readonly ConflictPlanEntry[] = []): string {
  const { unit, piece, suggestion } = conflict;
  const key = piece.key[piece.key.length - 1] ?? "";
  if (piece.kind === "text") return suggestion?.question ?? samePassage(conflict);
  const item = itemOf(conflict, plan);
  const name = item?.name || unit.name || fileName(unit.path);
  if (piece.kind === "file") return unit.kind === "plan" ? "Which version of the plan is right?" : `Which version of ${name} is right?`;
  if (piece.kind === "edits") return `${name} is implemented already. What happens with the edits?`;
  if (piece.kind === "image") return "Which picture is right?";
  if (piece.kind === "links") {
    const [from, to] = linkEnds(conflict, plan);
    return linkOf(conflict.inUse.value) ? "Which one comes first?" : `Does ${to} wait for ${from}?`;
  }
  if (piece.kind === "presence") {
    if (unit.kind === "plan") return `Does ${name} stay in the plan?`;
    if (unit.kind === "note") return "Does this note stay?";
    return `Does ${name} stay?`;
  }
  switch (unit.kind) {
    case "plan":
      return FIELD_QUESTIONS[key]?.(name) ?? `Which ${key} is right?`;
    case "task":
      if (piece.kind === "place") return `In which folder does ${name} stand?`;
      return key === "name" ? "Which name is right?" : `Which ${key} is right?`;
    case "setting":
      return `Which value has “${settingName(piece.key).label}”?`;
    case "agent":
      return `Which ${AGENT_FIELDS[key] ?? key} does ${name} have?`;
    case "file_type":
      return `What is ${fileName(typedFile(conflict))}?`;
    case "hld":
      return `Does “${key}” need a ticket?`;
    default:
      return `Which ${key} is right?`;
  }
}

export const fileName = (path: string): string => path.split("/").filter(Boolean).pop() ?? path;

export interface PlaceWords {
  /** The short mark, for example `FTR`. */
  chip: string;
  /** What kind of mark it is, for its colour. */
  tone: "feature" | "task" | "agent" | "doc" | null;
  text: string;
}

const CHIPS: Record<string, string> = { milestone: "MLS", epic: "EPC", feature: "FTR", task: "TSK", defect: "DFT" };

/** CFP-FR-STJB: where the thing is. */
export function placeOf({ unit, piece }: Pick<Conflict, "unit" | "piece">, item: PlanItem | null): PlaceWords {
  switch (unit.kind) {
    case "plan":
      if (!item) return { chip: "MAP", tone: "feature", text: "Map" };
      return {
        chip: CHIPS[item.kind] ?? "MAP",
        tone: item.kind === "task" ? "task" : "feature",
        text: `Map, ${KIND_WORDS[item.kind as ConflictPlanEntry["kind"]] ?? "item"} ${item.name}`,
      };
    case "task":
      return { chip: "TSK", tone: "task", text: `Task ${unit.name || fileName(unit.path)}` };
    case "setting":
      return { chip: "SET", tone: null, text: settingName(piece.key).place };
    case "agent":
      return { chip: "AGT", tone: "agent", text: `Agent ${unit.name}` };
    case "note":
      return { chip: "NTE", tone: null, text: unit.name ? `Note “${unit.name}”` : "Note" };
    case "file_type":
      return { chip: "DOC", tone: "doc", text: `File ${piece.key[1] ?? unit.path}` };
    case "hld":
      return { chip: "HLD", tone: "doc", text: piece.key[1] ? `HLD part ${piece.key[1]}` : "HLD decisions" };
    default:
      return { chip: "FILE", tone: null, text: unit.path };
  }
}

/** The longest value that a button names. */
const BUTTON_LIMIT = 22;

/** CFP-FR-SQKZ: the word of the button that takes a version. */
export function takeWords(conflict: Conflict, version: ConflictVersion, plan: readonly ConflictPlanEntry[]): string {
  const { piece } = conflict;
  if (piece.kind === "presence") return version.value === null ? "Remove it" : "Keep it";
  if (piece.kind === "links") {
    if (version.value === null) return "Without this link";
    const words = `${linkEnds({ ...conflict, inUse: version, waiting: version }, plan)[0]} first`;
    return words.length <= BUTTON_LIMIT + 6 ? words : "This order";
  }
  if (piece.kind === "value" || piece.kind === "place") {
    const words = valueWords(conflict, version.value, plan);
    if (words.length <= BUTTON_LIMIT && version.value !== null && version.value !== "") return `Use ${words}`;
  }
  return version.you ? "Use mine" : `Use ${shortName(version.by)}’s`;
}

/** CFP-FR-RXVD: the answer of the agent in one row. */
export function answerWords(conflict: Conflict, plan: readonly ConflictPlanEntry[]): string | null {
  const answer = conflict.suggestion?.use;
  if (!answer) return null;
  if (answer === "text") return conflict.piece.kind === "text" ? "both, in one text" : (conflict.suggestion?.text ?? "");
  const version = answer === "in_use" ? conflict.inUse : conflict.waiting;
  return chosenWords(conflict, version, plan);
}

function chosenWords(conflict: Conflict, version: ConflictVersion, plan: readonly ConflictPlanEntry[]): string {
  if (conflict.piece.kind === "presence") return version.value === null ? "remove it" : "keep it";
  if (conflict.piece.kind === "value" || conflict.piece.kind === "place") {
    const words = valueWords(conflict, version.value, plan);
    if (words.length <= 40) return words;
  }
  if (conflict.piece.kind === "links" && version.value !== null) return takeWords(conflict, version, plan);
  return version.you ? "yours" : `the one of ${shortName(version.by)}`;
}

/** CFP-FR-VIUZ: what the author chose. */
export function decidedWords(conflict: Conflict, plan: readonly ConflictPlanEntry[]): string {
  const { decision } = conflict;
  if (!decision) return "";
  if (decision.use === "text") {
    if (conflict.piece.kind !== "text") return valueWords(conflict, decision.value ?? decision.text, plan);
    return conflict.suggestion?.use === "text" && conflict.suggestion.text === decision.text ? "Both, in one text" : "A text of your own";
  }
  const version = decision.use === "in_use" ? conflict.inUse : conflict.waiting;
  return capital(chosenWords(conflict, version, plan));
}

interface Link {
  from: string;
  to: string;
}

export const linkOf = (value: unknown): Link | null =>
  value && typeof value === "object" && "from" in value && "to" in value ? (value as Link) : null;

/** The names of the two items of a link, the first one first. */
export function linkEnds(conflict: Pick<Conflict, "inUse" | "waiting">, plan: readonly ConflictPlanEntry[]): [string, string] {
  const link = linkOf(conflict.waiting.value) ?? linkOf(conflict.inUse.value);
  return [nameIn(plan, link?.from) ?? "One item", nameIn(plan, link?.to) ?? "another item"];
}

/** A text with no markup characters, for reading. Lines stay lines. */
export function readable(text: string): string {
  return text
    .split("\n")
    .map((line) =>
      line
        .replace(/^\s{0,3}#{1,6}\s+/, "")
        .replace(/^(\s*)[-*+]\s+/, "$1• ")
        .replace(/\*\*(.+?)\*\*/g, "$1")
        .replace(/`([^`]+)`/g, "$1")
        .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1"),
    )
    .join("\n")
    .trim();
}

/** The nearest text above and below a passage, for its place. */
export function aroundPassage(conflict: Conflict): { above: string; below: string; section: string | null } {
  const passage = conflict.piece.passage;
  if (!passage) return { above: "", below: "", section: null };
  const lines = passage.text.split("\n");
  const { start, len } = passage.span;
  const filled = (line: string) => line.trim() !== "";
  const above = lines.slice(0, start).reverse().find(filled) ?? "";
  const below = lines.slice(start + len).find(filled) ?? "";
  const heading = lines.slice(0, start).reverse().find((line) => /^#{1,6}\s/.test(line));
  // The heading stands in the place of the thing already.
  return { above: above === heading ? "" : readable(above), below: readable(below), section: heading ? readable(heading) : null };
}

/** The time of a version: the clock today, else the day too. */
export function timeWords(iso: string, now = new Date()): string {
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) return "";
  const clock = at.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
  if (at.toDateString() === now.toDateString()) return clock;
  return `${at.toLocaleDateString("en-GB", { day: "numeric", month: "short" })}, ${clock}`;
}

/** CFP-FR-JBAB, CFP-FR-PYKA: what a version is now. */
export function standingWords(conflict: Conflict, version: ConflictVersion): string {
  if (version === conflict.inUse) return conflict.shared ? "in use" : "only here";
  return conflict.shared ? "waits" : "shared";
}

/** CFP-FR-JMXC: a refusal in words. */
export function refusalWords(code: string): string {
  switch (code) {
    case "conflict_result_invalid":
      return "This value does not fit here, so nothing was saved. Choose another one.";
    case "conflict_not_found":
      return "This conflict is decided already.";
    default:
      return "The answer could not be written. Try again.";
  }
}

/** CFP-FR-MCEG: the thing and the value of a notice. */
export function noticeWords(unit: ConflictUnit, value: unknown, conflict: Pick<Conflict, "unit" | "piece">): string {
  const place = placeOf(conflict, null).text;
  if (value === null) return `${place}: removed`;
  if (conflict.piece.kind !== "value") return place;
  const words = valueWords({ ...conflict, inUse: { value } } as Conflict, value);
  return unit.kind === "setting" ? `${settingName(conflict.piece.key).label}: ${words}` : `${place}: ${words}`;
}
