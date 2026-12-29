/**
 * The pure parts of the Dashboard conversation (`DSH-dashboard.md`): the parts
 * of a long conversation that are read (DSH-FR-QJEY), the cut after a pause
 * (DSH-FR-HELS, DSH-FR-IVLU, DSH-FR-EIUY), and the rows of what changed
 * (DSH-FR-BGUK, DSH-FR-WYXZ).
 */
import type { FactoryPlan } from "../../../state/factoryPlan";
import type { FactoryBrief } from "../../../types/factoryBrief";
import type { MaintainerAction } from "../../../types/maintainer";
import type { Comment, FactoryState, InboxItem } from "../../../types";
import type { DecisionEntry, DueReminder } from "../../../types/conversation";
import { isQuiet } from "../../../state/newMessages";
import { clockOf, resultOf } from "../cards/CardParts";

/** DSH-FR-HELS. */
export const PAUSE_MS = 4 * 60 * 60 * 1000;

// ---- the parts of the conversation -------------------------------------------------

export interface Held {
  comments: Comment[];
  /** The count of the comments before the first one held. */
  earlier: number;
  /** The count of the comments after the last one held. Not zero only after a jump. */
  later: number;
}

/** The newest part, as an answer or an event of the core carries it. */
export interface Newest {
  comments: readonly Comment[];
  earlier: number;
}

/** The text of each comment that was compared, so it is made one time. */
const texts = new WeakMap<Comment, string>();
const textOf = (comment: Comment): string => {
  const known = texts.get(comment);
  if (known !== undefined) return known;
  const text = JSON.stringify(comment);
  texts.set(comment, text);
  return text;
};

/**
 * Each event of the core brings new objects for all comments. A comment that did not
 * change keeps its object, so that its block is not drawn again.
 */
export function keepSame(held: readonly Comment[], newest: readonly Comment[]): Comment[] {
  const known = new Map(held.map((c) => [c.id, c]));
  return newest.map((c) => {
    const before = known.get(c.id);
    return before && textOf(before) === textOf(c) ? before : c;
  });
}

/**
 * DSH-FR-QJEY: what is held after a new newest part arrives. The held comments
 * stay, and the new ones join after them. With no comment in common there is a
 * gap, so the newest part replaces what was held. After a jump (`later` is not
 * zero) the page stays where the author reads.
 */
export function mergeNewest(held: Held | null, incoming: Newest): Held {
  const newest = { ...incoming, comments: keepSame(held?.comments ?? [], incoming.comments) };
  const fresh: Held = { comments: [...newest.comments], earlier: newest.earlier, later: 0 };
  if (!held || held.comments.length === 0 || newest.comments.length === 0) return fresh;
  if (held.later > 0) {
    const known = held.earlier + held.comments.length + held.later;
    const now = newest.earlier + newest.comments.length;
    return now === known ? held : { ...held, later: Math.max(1, now - held.earlier - held.comments.length) };
  }
  const first = newest.comments[0].id;
  const at = held.comments.findIndex((c) => c.id === first);
  if (at < 0) {
    // A held part that is inside the newest one is old.
    return fresh;
  }
  return { comments: [...held.comments.slice(0, at), ...newest.comments], earlier: held.earlier, later: 0 };
}

/** An earlier part joins before what is held. */
export function mergeEarlier(held: Held, page: { comments: readonly Comment[]; earlier: number }): Held {
  const known = new Set(held.comments.map((c) => c.id));
  return { ...held, comments: [...page.comments.filter((c) => !known.has(c.id)), ...held.comments], earlier: page.earlier };
}

/** A later part joins after what is held, after a jump. */
export function mergeLater(held: Held, page: { comments: readonly Comment[]; later: number }): Held {
  const known = new Set(held.comments.map((c) => c.id));
  return { ...held, comments: [...held.comments, ...page.comments.filter((c) => !known.has(c.id))], later: page.later };
}

// ---- the cut -----------------------------------------------------------------------

/**
 * The kept value of the cut: an instant, or `shown:<comment id>` after the
 * author opened the earlier messages. The second form keeps the same pause
 * from cutting the conversation again.
 */
export type Cut = { at: string } | { shownUpTo: string } | null;

const SHOWN = "shown:";

export function readCut(value: string | null): Cut {
  if (!value) return null;
  if (value.startsWith(SHOWN)) return { shownUpTo: value.slice(SHOWN.length) };
  return Number.isNaN(Date.parse(value)) ? null : { at: value };
}

export const cutValue = (cut: Cut): string | null => (!cut ? null : "at" in cut ? cut.at : `${SHOWN}${cut.shownUpTo}`);

/**
 * DSH-FR-HELS: the cut that a pause makes now, or null where nothing changes. An event
 * with nothing to do ends no pause (DSH-FR-PXVV), and the cut stands before the first
 * new message `newFrom` (DSH-FR-JIEE).
 */
export function cutAfterPause(cut: Cut, comments: readonly Comment[], now: number, answering: boolean, newFrom: string | null = null): Cut | null {
  const spoken = comments.reduce((found, c, at) => (isQuiet(c) ? found : at), -1);
  if (spoken < 0 || answering) return null;
  const at = Date.parse(comments[spoken].createdAt);
  if (Number.isNaN(at) || now - at < PAUSE_MS) return null;
  if (cut && "shownUpTo" in cut) {
    // The author opened the messages of this pause.
    const opened = comments.findIndex((c) => c.id === cut.shownUpTo);
    if (opened >= spoken) return null;
  }
  const end = newFrom === null ? comments.length : comments.findIndex((c) => c.id === newFrom);
  const last = comments[end - 1];
  if (!last || (cut && "at" in cut && Date.parse(cut.at) >= Date.parse(last.createdAt))) return null;
  return { at: last.createdAt };
}

/** The index of the first comment that shows. */
export function firstShown(comments: readonly Comment[], cut: Cut): number {
  if (!cut || !("at" in cut)) return 0;
  const at = Date.parse(cut.at);
  const index = comments.findIndex((c) => Date.parse(c.createdAt) > at);
  // DSH-FR-PXVV: events with nothing to do do not end the rest of the page.
  return index < 0 || comments.slice(index).every(isQuiet) ? comments.length : index;
}

const WEEKDAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
const daysBetween = (at: Date, now: Date) => Math.round((startOfDay(now) - startOfDay(at)) / 86_400_000);

/** `Today`, `Yesterday`, `Thursday`, or `18 December`. */
export function dayWords(iso: string, now: Date): string {
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) return "";
  const days = daysBetween(at, now);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return WEEKDAYS[at.getDay()];
  const words = `${at.getDate()} ${MONTHS[at.getMonth()]}`;
  return at.getFullYear() === now.getFullYear() ? words : `${words} ${at.getFullYear()}`;
}

/** `Sunday 27 December`. */
export const headingOf = (now: Date): string => `${WEEKDAYS[now.getDay()]} ${now.getDate()} ${MONTHS[now.getMonth()]}`;

const pad = (n: number) => String(n).padStart(2, "0");

/** `yesterday, 18:10`. */
export function sinceWords(iso: string, now: Date): string {
  const at = new Date(iso);
  const day = dayWords(iso, now);
  const spoken = day === "Today" || day === "Yesterday" ? day.toLowerCase() : day;
  return `${spoken}, ${pad(at.getHours())}:${pad(at.getMinutes())}`;
}

// ---- what changed -------------------------------------------------------------------

export interface ChangeRow {
  key: string;
  word: string;
  /** The name that the author can open, or null. */
  name: string | null;
  /** The words before and after the name. */
  before: string;
  after: string;
  open: { kind: "card"; inboxId: string } | { kind: "item"; itemId: string } | { kind: "note"; noteId: string } | null;
  /** DSH-FR-RNZW: the row offers **Update the plan**. */
  outside?: boolean;
}

export interface ChangesInput {
  brief: FactoryBrief | null;
  inbox: readonly InboxItem[] | null;
  plan: FactoryPlan | null;
  state: FactoryState | null;
  reminders: readonly DueReminder[] | null;
  agent: string;
}

function actionWords(action: MaintainerAction, name: string | null): { before: string; after: string } {
  const target = name ? "" : "new runs";
  switch (action.kind) {
    case "message":
      return { before: "Sent a message to ", after: `${target}.` };
    case "restart":
      return { before: action.outcome === "stopped_only" ? "Stopped " : "Restarted ", after: `${target}.` };
    case "hold":
      return { before: "Holds ", after: `${target} until other work merges.` };
    case "pause":
      return { before: "Paused new runs.", after: "" };
  }
}

/** DSH-FR-BGUK, DSH-FR-WYXZ, DSH-FR-YEAM: the rows, in their fixed order. */
export function changeRows({ brief, inbox, plan, state, reminders, agent }: ChangesInput): ChangeRow[] {
  const nameOf = (id: string) => plan?.byId.get(id)?.name ?? state?.items.find((i) => i.itemId === id)?.name ?? id;
  const items = inbox ?? [];
  const of = (kind: InboxItem["kind"]) => items.filter((i) => i.kind === kind);
  const card = (item: InboxItem, word: string, after: string): ChangeRow => ({
    key: item.id,
    word,
    name: item.itemId ? nameOf(item.itemId) : item.title,
    before: "",
    after,
    open: { kind: "card", inboxId: item.id },
  });
  const rows: ChangeRow[] = [
    ...of("run_question").map((i) => card(i, "asks", " needs an answer from you.")),
    ...of("failed_run").map((i) => card(i, "failed", " failed, and waits for your decision.")),
    ...of("merge").map((i) =>
      card(i, "ready", i.merge?.state === "green" || !i.merge ? " can merge." : " cannot merge yet, and needs you."),
    ),
    ...of("cost_gate").map((i) => ({ ...card(i, "limit", ""), name: "The limit is reached", after: ". New runs are paused." })),
  ];
  // A change that a card says already is not said again.
  const said = new Set(items.map((i) => i.itemId));
  const changed = (brief?.changed ?? []).filter((c) => !said.has(c.itemId));
  for (const c of changed.filter((c) => c.after === "merged")) {
    const by = state?.items.find((i) => i.itemId === c.itemId)?.mergedBy;
    rows.push({
      key: `merged:${c.itemId}`,
      word: "merged",
      name: nameOf(c.itemId),
      before: "",
      after: by === "rule" ? " is merged. The merge rule did it, because all checks passed." : " is merged.",
      open: { kind: "item", itemId: c.itemId },
    });
  }
  for (const c of changed.filter((c) => c.after === "running")) {
    rows.push({
      key: `started:${c.itemId}`,
      word: "started",
      name: nameOf(c.itemId),
      before: "",
      after: " runs now.",
      open: { kind: "item", itemId: c.itemId },
    });
  }
  for (const action of brief?.maintainer ?? []) {
    const name = action.itemId ? nameOf(action.itemId) : null;
    rows.push({
      key: action.id,
      word: agent,
      name: action.kind === "pause" ? null : name,
      ...actionWords(action, name),
      open: action.itemId ? { kind: "item", itemId: action.itemId } : null,
    });
  }
  const outside = brief?.outside?.length ?? 0;
  if (outside > 0) {
    rows.push({
      key: "outside",
      word: "outside",
      name: null,
      before: `${outside} ${outside === 1 ? "commit" : "commits"} merged with no task of the plan.`,
      after: "",
      open: null,
      outside: true,
    });
  }
  for (const note of reminders ?? []) {
    rows.push({ key: `note:${note.noteId}`, word: "remind", name: note.text, before: "", after: "", open: { kind: "note", noteId: note.noteId } });
  }
  return rows;
}

/** DSH-FR-RNZW: the message of the author that asks for the corrections of the plan. */
export function planUpdateRequest(brief: FactoryBrief): string {
  const lines = (brief.outside ?? []).slice(0, 20).map((o) => {
    const features = o.featureIds.length > 0 ? ` (${o.featureIds.join(", ")})` : "";
    return `- ${o.commit} ${o.title}${features}`;
  });
  return `These commits merged with no task of the plan:\n\n${lines.join("\n")}\n\nCompare them with the plan, and propose its corrections.`;
}

// ---- the decisions between the messages ----------------------------------------------

/**
 * DSH-FR-SFTB: the entries that a decision row shows. The card of a
 * comment that is held here shows its decision itself, and the answers to a
 * question set of this conversation are messages of it.
 */
export function looseEntries(entries: readonly DecisionEntry[], comments: readonly Pick<Comment, "id">[], discussionId: string | null): DecisionEntry[] {
  const held = new Set(comments.map((c) => c.id));
  const undone = new Set(entries.flatMap((e) => (e.undoes ? [e.undoes] : [])));
  const answersHere = (e: DecisionEntry) => e.kind === "answer" && !e.inboxId && e.discussionId === discussionId;
  return entries.filter(
    (e) => e.outcome !== "undone" && !undone.has(e.id) && !(e.commentId && held.has(e.commentId)) && !answersHere(e),
  );
}

/** The entries that stand before each comment, by its id, and those after the last one. */
export function placeEntries<E extends { at: string }>(
  entries: readonly E[],
  comments: readonly Pick<Comment, "id" | "createdAt">[],
): { before: Map<string, E[]>; tail: E[] } {
  const before = new Map<string, E[]>();
  const tail: E[] = [];
  for (const entry of entries) {
    const next = comments.find((c) => Date.parse(c.createdAt) > Date.parse(entry.at));
    if (!next) tail.push(entry);
    else before.set(next.id, [...(before.get(next.id) ?? []), entry]);
  }
  return { before, tail };
}

/** DSH-FR-HKZM: one line of the open row: equal neighbours are one line with their count. */
export interface DecisionLine {
  at: string;
  text: string;
  count: number;
}

export interface DecisionGroup {
  key: string;
  title: string;
  /** The newest decision that has a thing to open. */
  opens: DecisionEntry | null;
  lines: DecisionLine[];
}

/** What a decision did, with no name: `Merged`, `Go given: 2 items approved`, or `Rejected: Already done.` */
function deedOf(entry: DecisionEntry): string {
  const deed = deedWords(entry);
  return entry.reason ? `${deed}: ${entry.reason}` : deed;
}

function deedWords(entry: DecisionEntry): string {
  const { words, subject } = entry;
  const at = entry.kind === "answer" || subject.name === "" ? -1 : words.indexOf(subject.name);
  if (at < 0) return words;
  const rest = words.slice(at + subject.name.length);
  return `${entry.kind === "discard" ? "Run discarded" : resultOf(entry)}${rest.startsWith(":") ? rest : ""}`;
}

/** DSH-FR-HKZM: the entries of one row by their group, in the order of the first entry of each. */
export function decisionGroups(entries: readonly DecisionEntry[]): DecisionGroup[] {
  const groups = new Map<string, DecisionGroup>();
  for (const entry of entries) {
    const { key, title } = entry.group ?? { key: `${entry.subject.kind}:${entry.subject.name}`, title: entry.subject.name };
    const group = groups.get(key) ?? { key, title, opens: null, lines: [] };
    groups.set(key, group);
    if (entry.subject.ref !== null) group.opens = entry;
    const text = deedOf(entry);
    const last = group.lines[group.lines.length - 1];
    if (last?.text === text) last.count += 1;
    else group.lines.push({ at: entry.at, text, count: 1 });
  }
  return [...groups.values()];
}

/** `4 runs discarded`, or `Started again, 2 times`. */
export const lineWords = ({ text, count }: DecisionLine): string =>
  count === 1 ? text : text === "Run discarded" ? `${count} runs discarded` : `${text}, ${count} times`;

/** DSH-FR-QWVA: `15 decisions on 3 topics`, or `4 decisions: Card vault`. */
export function decisionSummary(entries: readonly DecisionEntry[], groups: readonly DecisionGroup[]): string {
  const count = `${entries.length} decisions`;
  return groups.length === 1 ? `${count}: ${groups[0].title}` : `${count} on ${groups.length} topics`;
}

/**
 * DSH-FR-QWVA: the time of a decision. It has its day too where that is not the day of
 * `under`, the line that the row stands under, or where the row has several days.
 */
export function decisionTimes(entries: readonly DecisionEntry[], now: Date, under: string | null): (iso: string) => string {
  const days = new Set([...entries.map((e) => e.at), ...(under ? [under] : [])].map((at) => dayWords(at, now)));
  return (iso) => (days.size > 1 ? `${dayWords(iso, now)} ${clockOf(iso)}` : clockOf(iso));
}

/** DSH-FR-VJQK: the paths of the documents that the agent made while it answered, in order. */
export const createdDocuments = (comment: Pick<Comment, "toolCalls">): string[] =>
  (comment.toolCalls ?? []).flatMap((call) =>
    call.tool === "create_document" && call.state === "done" && call.keyInput ? [call.keyInput] : [],
  );
