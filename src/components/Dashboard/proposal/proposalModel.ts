/**
 * The pure parts of the review of a plan proposal on the Dashboard
 * (`DPR-dashboard-proposal-review.md`): the parts in the order of the work, the
 * name of the work, what **Leave out** takes with it, and the sentence of the
 * foot. It decides no rule itself.
 */
import { isRetryable, isTaskRow, notApprovedText, rowOp, rowTitle } from "../../../state/mapPlan/derive";
import { orderedTaskRows, packageIsOpen, packageOfRow, rowsBefore } from "../../../state/mapPlan/packages";
import type { FactoryItem, FactoryItemStatus, FactoryState, GoPreview, IssueKind, MapPlanProposal, MapPlanRow, OrderRef, RowChange } from "../../../types";
import { ticketOf } from "../../../state/mapPlan/ticket";
import { parseFeatureBody } from "../../Roadmap/featureBody";
import { acceptedItemId, sourceOf } from "../../Roadmap/roadmapModel";

export const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** Reads the kind of a Type name of the plan, or null where nothing names it. */
export type KindOfType = (type: string | null) => IssueKind | null;

/** DPR-FR-PCHJ: a new task that has no feature and no plan item, so it changes no plan. */
const isOwnTask = (row: MapPlanRow): boolean => row.kind === "new_draft" && !row.fields.item && !row.fields.parentRow;

/** DPR-FR-SEAJ: one part of the page. */
export interface Part {
  key: string;
  row: MapPlanRow;
  level: "milestone" | "item" | "task" | "other";
  /** The number of a task in its feature, or of a feature in its milestone. */
  number: number | null;
  /** The part that holds it, for a task of a package. */
  head: string | null;
}

/** DPR-FR-SEAJ: the new features and defects, each one after the ones that its tasks wait for. */
function orderedItems(proposal: MapPlanProposal): MapPlanRow[] {
  const left = proposal.rows.filter((row) => row.kind === "create_issue");
  const featureOf = (key: string) => {
    const row = proposal.rows.find((r) => r.key === key);
    return row?.kind === "new_draft" ? row.fields.parentRow : undefined;
  };
  const before = new Map(left.map((item) => [item.key, new Set(orderedTaskRows(proposal, item.key).flatMap(rowsBefore).map(featureOf))]));
  const ordered: MapPlanRow[] = [];
  while (left.length > 0) {
    // A loop of the order has no first item, so its items keep the proposal order.
    const at = left.findIndex((item) => !left.some((other) => other !== item && before.get(item.key)?.has(other.key)));
    ordered.push(...left.splice(Math.max(at, 0), 1));
  }
  return ordered;
}

/** DPR-FR-SEAJ: a milestone, then each feature with its tasks after it, then each other row. */
export function partsOf(proposal: MapPlanProposal): Part[] {
  const parts: Part[] = [];
  const placed = new Set<string>();
  const put = (part: Part) => {
    if (placed.has(part.key)) return;
    placed.add(part.key);
    parts.push(part);
  };
  const isMilestone = (row: MapPlanRow) => row.kind === "create_milestone" || row.kind === "modify_milestone";
  const items = orderedItems(proposal);
  const numbered = items.length > 1;
  let at = 0;
  const putItem = (row: MapPlanRow) => {
    if (placed.has(row.key)) return;
    put({ key: row.key, row, level: "item", number: numbered ? ++at : null, head: null });
    orderedTaskRows(proposal, row.key).forEach((task, i) => put({ key: task.key, row: task, level: "task", number: i + 1, head: row.key }));
  };
  for (const row of proposal.rows.filter(isMilestone)) {
    put({ key: row.key, row, level: "milestone", number: null, head: null });
    items.filter((i) => i.kind === "create_issue" && i.fields.milestoneRow === row.key).forEach(putItem);
  }
  items.forEach(putItem);
  proposal.rows.forEach((row) => put({ key: row.key, row, level: "other", number: null, head: null }));
  return parts;
}

/** DPR-FR-NFQX: what a row is, in one or two words. */
export function whatOf(row: MapPlanRow, proposal: MapPlanProposal, kindOf: KindOfType): string {
  switch (row.kind) {
    case "create_milestone":
      return "New milestone";
    case "modify_milestone":
      return "Change of a milestone";
    case "new_draft":
      return "New task";
    case "modify_draft":
      return "Change of a task";
    case "drop_draft":
      return "Task to remove";
    case "modify_issue":
      return rowOp(row) === "withdrawn" ? "Item to close" : "Change of a plan item";
    case "create_issue": {
      const named = kindOf(row.fields.type ?? null);
      // DPR-FR-HWSE: a ticket is there already.
      if (row.fields.ticket) return named === null ? "Existing ticket" : `Existing ${named}`;
      const kind = named ?? (orderedTaskRows(proposal, row.key).length > 0 || parseFeatureBody(row.fields.body ?? "").form ? "feature" : null);
      return kind === "feature" ? "New feature" : kind === "defect" ? "New defect" : kind === "epic" ? "New epic" : "New plan item";
    }
  }
}

/** The kind alone, for a button: `Defect` of `New defect` and of `Existing defect`. */
export const kindWord = (what: string): string => capital(what.replace(/^(New|Existing) /, ""));

/** The text of a row, as Markdown. Empty where it has none. */
export function textOf(row: MapPlanRow): string {
  switch (row.kind) {
    case "create_issue":
    case "new_draft":
      return row.fields.body ?? "";
    case "create_milestone":
      return row.fields.description ?? "";
    default:
      return "";
  }
}

/** The first letter as a capital. */
export const capital = <T extends string | null>(text: T): T => (text ? `${text[0].toUpperCase()}${text.slice(1)}` : text) as T;

/** The names of the fields that do not read as they are stored. */
const FIELD_WORDS: Partial<Record<RowChange["field"], string>> = { body: "the text", title: "the title", name: "the name", description: "the description", after: "the order", milestone: "the milestone", parent: "the parent", labels: "the labels", type: "the type", status: "the status", priority: "the priority", release: "the release", hld: "the HLD features", due: "the due date", state: "the state", close: "the state" };

const sentenceOf = (words: readonly string[]): string =>
  words.length < 2 ? (words[0] ?? "") : `${words.slice(0, -1).join(", ")} and ${words[words.length - 1]}`;

/** DPR-FR-HWSE: the name of the work, with its first line of text. */
export interface Head {
  /** `New feature`, or null where the proposal is about several things. */
  what: string | null;
  name: string;
  line: string | null;
}

export function headOf(proposal: MapPlanProposal, kindOf: KindOfType): Head {
  const parts = partsOf(proposal);
  const tops = parts.filter((p) => p.level !== "task");
  const first = tops[0];
  const one = first && (tops.length === 1 || (first.row.kind === "create_milestone" && tops.slice(1).every((p) => p.level === "item")));
  if (!one) return { what: null, name: "Plan proposal", line: null };
  const { row } = first;
  const doc = row.kind === "create_issue" ? parseFeatureBody(row.fields.body ?? "") : null;
  if (row.kind === "modify_issue" || row.kind === "modify_draft" || row.kind === "modify_milestone") {
    return { what: whatOf(row, proposal, kindOf), name: rowTitle(row), line: `Changes ${sentenceOf(row.fields.changes.map((c) => FIELD_WORDS[c.field] ?? c.field))}.` };
  }
  const text = textOf(row).split("\n").find((l) => l.trim() !== "" && !l.startsWith("#")) ?? null;
  return { what: whatOf(row, proposal, kindOf), name: rowTitle(row), line: capital(doc?.value ?? (doc?.summaryLine || text)) };
}

/** What the parts are, counted: `new feature, 2 tasks`. */
export function countsOf(proposal: MapPlanProposal, kindOf: KindOfType): string {
  const of = (level: Part["level"]) => partsOf(proposal).filter((p) => p.level === level);
  const items = of("item");
  const own = of("other").filter((p) => isOwnTask(p.row)).length;
  const tasks = of("task").length + own;
  const milestones = of("milestone").length;
  const others = of("other").length - own;
  const what = items.length === 1 ? whatOf(items[0].row, proposal, kindOf).toLowerCase() : null;
  return [
    milestones > 0 ? count(milestones, "milestone") : null,
    what ?? (items.length > 0 ? count(items.length, "feature") : null),
    tasks > 0 ? count(tasks, "task") : null,
    others > 0 ? (items.length + milestones > 0 ? count(others, "other change") : count(others, "change")) : null,
  ]
    .filter(Boolean)
    .join(", ");
}

/** DPR-FR-UVNO: what a part waits for, in the words of its parts. */
export function whenOf(part: Part, parts: readonly Part[]): string {
  const { row } = part;
  if (row.kind !== "new_draft") return "";
  const words = (row.fields.after ?? []).map((ref: OrderRef) => {
    if (!("row" in ref)) return ref.name;
    const named = parts.find((p) => p.key === ref.row);
    return named?.number && named.head === part.head ? `task ${named.number}` : named ? rowTitle(named.row) : "another task";
  });
  return words.length > 0 ? `after ${sentenceOf(words)}` : "starts at once";
}

/** DPR-FR-XRAV: the rows that go when `key` is left out: its tasks, and each one that waits for a row that goes. */
export function leaveOutKeys(proposal: MapPlanProposal, key: string): string[] {
  const out = new Set([key]);
  for (let grew = true; grew; ) {
    grew = false;
    for (const row of proposal.rows) {
      if (out.has(row.key) || row.state !== "waiting") continue;
      const parent = row.kind === "new_draft" ? row.fields.parentRow : undefined;
      if ((parent !== undefined && out.has(parent)) || rowsBefore(row).some((k) => out.has(k))) {
        out.add(row.key);
        grew = true;
      }
    }
  }
  return proposal.rows.map((r) => r.key).filter((k) => out.has(k));
}

/** DPR-FR-XRAV: whether something still waits after **Leave out**. A milestone holds its features, so it stays. */
export const canLeaveOut = (proposal: MapPlanProposal, { key, level }: Part): boolean => {
  if (level === "milestone") return false;
  const out = leaveOutKeys(proposal, key);
  return proposal.rows.some((r) => r.state === "waiting" && !out.includes(r.key) && r.kind !== "create_milestone");
};

/** DPR-FR-XRAV: the rows that come back with `key`: its feature, and what it waits for. */
export function takeBackKeys(proposal: MapPlanProposal, key: string): string[] {
  const back = new Set<string>();
  const visit = (at: string) => {
    const row = proposal.rows.find((r) => r.key === at);
    if (!row || back.has(at) || row.state !== "rejected") return;
    back.add(at);
    if (row.kind === "new_draft" && row.fields.parentRow !== undefined) visit(row.fields.parentRow);
    rowsBefore(row).forEach(visit);
  };
  visit(key);
  return proposal.rows.map((r) => r.key).filter((k) => back.has(k));
}

/** The packages that a Go still has to do, in the order of the work. */
export const openPackages = (proposal: MapPlanProposal, stopped: ReadonlySet<string> = new Set()): MapPlanRow[] =>
  orderedItems(proposal).filter((row) => packageOfRow(proposal, row.key) !== null && (packageIsOpen(proposal, row) || stopped.has(row.key)));

/** DPR-FR-YBQI: the new tasks of a feature that the plan has, which wait or were just made. */
export const looseTasks = (proposal: MapPlanProposal) =>
  proposal.rows.filter(
    (r): r is Extract<MapPlanRow, { kind: "new_draft" }> =>
      r.kind === "new_draft" && r.fields.parentRow === undefined && r.fields.item?.kind === "feature" && r.state !== "rejected",
  );

/** DPR-FR-ESGD: which acts the proposal has. */
export type ActKind = "go" | "accept" | "accept_and_approve" | "unpublished" | "retry" | "none";

/** The tasks that the proposal made and that are not in the plan, by their feature (DPR-FR-LWFN). */
export function notInPlan(proposal: MapPlanProposal, state: FactoryState | null, rows: ReadonlySet<string> | null = null): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const row of proposal.rows.filter((r) => rows === null || rows.has(r.key))) {
    const taskId = row.kind === "new_draft" && row.state === "accepted" ? row.result?.draftId : undefined;
    const held = taskId ? state?.unpublished.find((u) => u.taskId === taskId && u.itemId === null) : undefined;
    if (taskId && held) out.set(held.featureId, [...(out.get(held.featureId) ?? []), taskId]);
  }
  return out;
}

/** The features that this proposal made and that are not approved, so none of their tasks can start. */
export function openFeatures(proposal: MapPlanProposal, state: FactoryState | null): string[] {
  const made = proposal.rows.flatMap((row) => (row.kind === "create_issue" && row.state === "accepted" ? [acceptedItemId(row, sourceOf(proposal))] : []));
  return (state?.items ?? []).filter((i) => i.kind === "feature" && i.approval !== "approved" && made.includes(i.itemId)).map((i) => i.itemId);
}

/** The features of the plan that new tasks of the proposal belong to and that are not approved. The Go does not approve them. */
function waitingFeatures(tasks: readonly MapPlanRow[], state: FactoryState | null): string[] {
  const names = new Map(tasks.flatMap((r) => (r.kind === "new_draft" && r.fields.item?.kind === "feature" ? [[String(r.fields.item.id), r.fields.item.name] as const] : [])));
  return [...names].filter(([id]) => state?.items.some((i) => i.itemId === id && i.approval !== "approved")).map(([, name]) => name);
}

/** The approved items whose text the waiting rows change, so that their approval ends (DPR-FR-AZKO). */
export function endsApprovalOf(proposal: MapPlanProposal, state: FactoryState | null): string[] {
  const source = sourceOf(proposal);
  return proposal.rows.flatMap((row) => {
    if (row.kind !== "modify_issue" || row.state !== "waiting" || rowOp(row) === "withdrawn") return [];
    if (row.fields.changes.some((c) => c.field === "close")) return [];
    const id = acceptedItemId({ ...row, state: "accepted" }, source);
    return id && state?.items.some((i) => i.itemId === id && (i.approval === "approved" || i.approval === "scope_changed")) ? [id] : [];
  });
}

export function actOf(proposal: MapPlanProposal, state: FactoryState | null): ActKind {
  if (proposal.rows.some((r) => r.state === "waiting")) {
    if (openPackages(proposal).length > 0 || looseTasks(proposal).some((r) => r.state === "waiting")) return "go";
    return endsApprovalOf(proposal, state).length > 0 ? "accept_and_approve" : "accept";
  }
  if (proposal.rows.some(isRetryable)) return "retry";
  return notInPlan(proposal, state).size > 0 ? "unpublished" : "none";
}

/** DPR-FR-OTYM: nothing is left to say or to do, so the card folds. A row that failed keeps it open. */
export const isDecided = (proposal: MapPlanProposal, act: ActKind): boolean => act === "none" && !proposal.rows.some((r) => r.state === "failed");

/** DPR-FR-ESGD: what the primary act does, after its bold name. */
export function actSentence(
  act: ActKind,
  proposal: MapPlanProposal,
  previews: readonly GoPreview[],
  state: FactoryState | null,
  kindOf: KindOfType,
): string {
  const parts = partsOf(proposal);
  const waits = (p: Part) => p.row.state === "waiting";
  const out = parts.filter((p) => p.row.state === "rejected" && (p.level === "task" || p.level === "item"));
  const left =
    out.length === 0
      ? ""
      : ` You left out ${out.length === 1 ? (out[0].number && out[0].level === "task" && parts.filter((p) => p.level === "item").length === 1 ? `task ${out[0].number}` : rowTitle(out[0].row)) : count(out.length, "part")}.`;
  if (act === "unpublished") {
    const n = [...notInPlan(proposal, state).values()].flat().length;
    return ` adds ${count(n, "task")} to the plan, approves ${n === 1 ? "it" : "them"}, and starts what can start.`;
  }
  if (act !== "go") {
    const n = parts.filter(waits).length;
    const only = parts.filter(waits);
    if (act === "accept_and_approve") {
      return ` changes ${count(n, "thing")} of the plan. The approval of ${count(endsApprovalOf(proposal, state).length, "item")} ends with it, so you approve again.${left}`;
    }
    // DPR-FR-PCHJ.
    if (only.every((p) => isOwnTask(p.row))) return ` adds ${count(n, "task")} to the project.${left}`;
    const adds = only.filter((p) => p.row.kind === "create_issue").length;
    return adds > 0
      ? ` adds ${count(adds, "item")} to the plan${n > adds ? `, and applies ${count(n - adds, "other change")}` : ""}. Nothing starts before you approve it.${left}`
      : ` applies ${count(n, "change")} to the plan.${left}`;
  }
  const inGo = new Set(openPackages(proposal).flatMap((head) => [head.key, ...orderedTaskRows(proposal, head.key).map((t) => t.key)]));
  const loose = new Set(looseTasks(proposal).filter((r) => r.state === "waiting").map((r) => r.key));
  const going = parts.filter((p) => waits(p) && (inGo.has(p.key) || loose.has(p.key)));
  const heads = going.filter((p) => p.level === "item");
  const tasks = going.filter((p) => p.row.kind === "new_draft");
  const milestones = parts.filter((p) => waits(p) && p.row.kind === "create_milestone").length;
  const rest = parts.filter((p) => waits(p) && !going.includes(p) && p.row.kind !== "create_milestone").length;
  const ticket = heads[0] ? ticketOf(heads[0].row) : null;
  const first = ticket ? `ticket #${ticket.number}` : `the ${heads[0] ? whatOf(heads[0].row, proposal, kindOf).replace("New ", "") : "feature"}`;
  const things = [
    milestones > 0 ? count(milestones, "milestone") : null,
    heads.length === 1 ? first : heads.length > 1 ? count(heads.length, "feature") : null,
    tasks.length > 0 ? count(tasks.length, "task") : null,
  ].filter((w): w is string => w !== null);
  const startKeys = new Set([
    ...previews.flatMap((p) => p.startsNow),
    ...tasks
      .filter((p) => loose.has(p.key) && p.row.kind === "new_draft" && (p.row.fields.after ?? []).length === 0 && waitingFeatures([p.row], state).length === 0)
      .map((p) => p.key),
  ]);
  const starting = going.filter((p) => startKeys.has(p.key));
  const one = starting.length === 1 && starting[0].number !== null && heads.length === 1 ? `task ${starting[0].number}` : count(starting.length, "task");
  const starts = state?.paused ? null : starting.length > 0 ? `starts ${one}` : null;
  const approves = `approves ${heads.length + tasks.length === 1 ? "it" : "them"}`;
  const closed = waitingFeatures(tasks.map((p) => p.row), state);
  const notYet = closed.length > 0 ? ` No task of ${sentenceOf(closed)} starts before you approve that feature.` : "";
  const does = starts ? `, ${approves}, and ${starts}` : ` and ${approves}`;
  return ` adds ${sentenceOf(things)} to the plan${does}.${rest > 0 ? ` It also applies ${count(rest, "other change")}.` : ""}${notYet}${state?.paused ? " New runs are paused, so nothing starts until you resume." : ""}${left}`;
}

export const STATUS_WORDS: Readonly<Record<FactoryItemStatus, string>> = {
  not_approved: "in the plan, not approved",
  no_text: "in the plan, with no text",
  shelved: "on the shelf",
  waiting: "waits for other work",
  ready: "ready to start",
  held: "held",
  running: "an agent works on it",
  awaiting_author: "waits for your answer",
  failed: "the run failed",
  awaiting_merge: "waits for its merge",
  merged: "merged",
  dropped: "dropped",
};

/** The tone of a state, as the modifier of a `dot`. */
export type StateDot = "active" | "live" | "deleted" | "draft";

/** DPR-FR-LWFN: how a decided part stands now, with the item to open. */
export function partState(part: Part, proposal: MapPlanProposal, state: FactoryState | null): { words: string; dot: StateDot; item: FactoryItem | null } | null {
  const { row } = part;
  if (row.state === "waiting") return null;
  if (row.state === "rejected") return { words: "left out", dot: "draft", item: null };
  if (row.state === "failed") return { words: "not done", dot: "deleted", item: null };
  const taskId = isTaskRow(row) && row.kind !== "drop_draft" ? row.result?.draftId : undefined;
  const itemId = acceptedItemId(row, sourceOf(proposal));
  const item =
    state?.items.find((i) => i.itemId === itemId || (taskId !== undefined && i.taskText?.kind === "task" && i.taskText.taskId === taskId)) ?? null;
  if (item?.kind === "feature") return { words: item.approval === "approved" ? "in the plan" : STATUS_WORDS.not_approved, dot: "active", item };
  if (item) {
    const dot = item.status === "running" ? "live" : item.status === "failed" ? "deleted" : item.status === "dropped" ? "draft" : "active";
    return { words: STATUS_WORDS[item.status], dot, item };
  }
  if (taskId !== undefined && state?.unpublished.some((u) => u.taskId === taskId)) return { words: "not in the plan yet", dot: "draft", item: null };
  return { words: notApprovedText(row) ? STATUS_WORDS.not_approved : "done", dot: "active", item: null };
}

/** DPR-FR-OTYM: the line of a decided proposal. */
export function resultOf(proposal: MapPlanProposal, state: FactoryState | null): { word: string; text: string } {
  const parts = partsOf(proposal).filter((p) => p.row.state === "accepted");
  if (parts.length === 0) return { word: "Rejected", text: "" };
  const items = parts.map((p) => partState(p, proposal, state)?.item ?? null).filter((i): i is FactoryItem => i !== null && i.kind !== "feature");
  const approved = items.filter((i) => i.approval === "approved").length;
  const done = items.filter((i) => i.status === "merged").length;
  const works = items.filter((i) => i.status === "running" || i.status === "awaiting_author").length;
  const text = [
    done > 0 ? `${done} of ${count(items.length, "task")} merged` : approved > 0 ? `${count(approved, "task")} approved` : items.length > 0 ? `${count(items.length, "task")} in the plan` : null,
    works > 0 ? `${works} in work` : null,
  ].filter(Boolean);
  return { word: approved > 0 ? "Go" : "Accepted", text: text.join(", ") };
}
