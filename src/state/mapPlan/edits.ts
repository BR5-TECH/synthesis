/**
 * The draft edits of the rows of a plan proposal (`MPV-map-proposal-review.md`
 * MPV-FR-LCDR): pure functions. A draft edit is a `RowEdits` value that the
 * tab holds until the accept. These functions tell which fields really differ
 * from the agent's values (MPV-FR-EDMK), and give the row as it would be after
 * the edits (MPV-FR-EDDV): the field changes, the blocked state, and the
 * operation all read that row.
 */
import type {
  GithubPlanIssueDetail,
  MapPlanBlock,
  MapPlanProposal,
  MapPlanRow,
  RowChange,
  RowEdits,
} from "../../types";

/** The names a mark and a log record use for a field. */
export type EditField =
  | "title"
  | "body"
  | "type"
  | "milestone"
  | "parent"
  | "labels"
  | "status"
  | "close"
  | "name"
  | "prompt";

/** The keys of `RowEdits` that make up each field. */
const KEYS: Readonly<Record<EditField, readonly (keyof RowEdits)[]>> = {
  title: ["title"],
  body: ["body"],
  type: ["type"],
  milestone: ["milestone"],
  parent: ["parent"],
  labels: ["labels", "labelsAdd", "labelsRemove"],
  status: ["status"],
  close: ["close"],
  name: ["name"],
  prompt: ["prompt"],
};

/** MPV-FR-FLED: the editable fields of a row, in the order the grid shows them. */
export function editableFields(row: MapPlanRow): EditField[] {
  switch (row.kind) {
    case "create_issue":
      return ["title", "type", "milestone", "parent", "labels", "body"];
    case "modify_issue":
      return ["title", "type", "milestone", "parent", "status", "labels", "close", "body"];
    case "new_draft":
      return ["name", "prompt"];
    default:
      return [];
  }
}

/** MPV-FR-RWED: whether a row can be edited now. */
export function isEditable(row: MapPlanRow, busy: boolean): boolean {
  return !busy && row.state === "waiting" && editableFields(row).length > 0;
}

const sameJson = (a: unknown, b: unknown) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

function sameNames(a: readonly string[] | undefined, b: readonly string[] | undefined): boolean {
  const left = (a ?? []).map((n) => n.toLowerCase()).sort();
  const right = (b ?? []).map((n) => n.toLowerCase()).sort();
  return sameJson(left, right);
}

/** The number of a milestone or parent value in any stored shape, or null. */
function numberOf(value: unknown): number | null {
  if (typeof value === "number") return value;
  if (value && typeof value === "object") {
    const { number, issue } = value as { number?: unknown; issue?: unknown };
    if (typeof number === "number") return number;
    if (typeof issue === "number") return issue;
  }
  return null;
}

const changeOf = (row: MapPlanRow, field: string): RowChange | undefined =>
  row.kind === "modify_issue" ? row.fields.changes.find((c) => c.field === field) : undefined;

/** The value of a field that the issue has now, from a read of the issue, or undefined where not known. */
export function nowValue(base: GithubPlanIssueDetail | null, field: EditField): unknown {
  if (base === null) return undefined;
  switch (field) {
    case "title":
      return base.title;
    case "body":
      return base.body;
    case "type":
      return base.issueType;
    case "milestone":
      return base.milestone === null ? null : { number: base.milestone, title: base.milestoneTitle ?? "" };
    case "parent":
      return base.parent === null ? null : { issue: base.parent };
    case "status":
      return base.status;
    case "close":
      return base.state === "closed" ? (base.closeReason ?? "completed") : "none";
    default:
      return undefined;
  }
}

/** The value of one key of the edits that the agent's row holds. Used to find an edit that equals it. */
export function agentValue(row: MapPlanRow, key: keyof RowEdits, base: GithubPlanIssueDetail | null): unknown {
  if (row.kind === "new_draft") return key === "name" ? row.fields.name : key === "prompt" ? row.fields.body : undefined;
  if (row.kind === "create_issue") {
    const f = row.fields;
    switch (key) {
      case "title":
        return f.title;
      case "body":
        return f.body ?? "";
      case "type":
        return f.type ?? null;
      case "milestone":
        return f.milestoneRow ? { row: f.milestoneRow } : (f.milestone ?? null);
      case "parent":
        return f.parent ?? null;
      case "labels":
        return f.labels;
      default:
        return undefined;
    }
  }
  if (row.kind !== "modify_issue") return undefined;
  const field: EditField | null =
    key === "labelsAdd" || key === "labelsRemove" ? "labels" : (key as EditField);
  const change = changeOf(row, field);
  if (key === "labelsAdd") return change?.added ?? [];
  if (key === "labelsRemove") return change?.removed ?? [];
  if (key === "close") {
    if (!change) return "none";
    return change.reason === "not_planned" || change.after === "not planned" ? "not_planned" : "completed";
  }
  if (change) return change.after;
  return nowValue(base, field);
}

function sameValue(key: keyof RowEdits, a: unknown, b: unknown): boolean {
  if (key === "labels" || key === "labelsAdd" || key === "labelsRemove") {
    return sameNames(a as string[] | undefined, b as string[] | undefined);
  }
  if (key === "milestone" || key === "parent") {
    const x = numberOf(a);
    const y = numberOf(b);
    return x !== null && y !== null ? x === y : sameJson(a, b);
  }
  if (key === "body") return (a ?? "") === (b ?? "");
  return sameJson(a, b);
}

/** MPV-FR-EDMK: the draft without the keys whose value equals the agent's value. An unknown agent value never matches. */
export function normalizeDraft(
  row: MapPlanRow,
  draft: RowEdits | undefined,
  base: GithubPlanIssueDetail | null,
): RowEdits {
  const out: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(draft ?? {}) as [keyof RowEdits, unknown][]) {
    if (value === undefined) continue;
    const held = agentValue(row, key, base);
    // A label list of a changed issue that the agent did not touch has no value to equal but the empty list.
    if (held !== undefined && sameValue(key, value, held)) continue;
    out[key] = value;
  }
  return out as RowEdits;
}

/** MPV-FR-EDMK: the fields that the draft really edits, in the order the grid shows them. */
export function editedFieldsOf(row: MapPlanRow, draft: RowEdits | undefined, base: GithubPlanIssueDetail | null): EditField[] {
  const edits = normalizeDraft(row, draft, base);
  return editableFields(row).filter((field) => KEYS[field].some((key) => edits[key] !== undefined));
}

/** The keys of a field, to set or to revert them together. */
export function keysOfField(field: EditField): readonly (keyof RowEdits)[] {
  return KEYS[field];
}

function setChange(changes: RowChange[], next: RowChange, base: GithubPlanIssueDetail | null): void {
  const at = changes.findIndex((c) => c.field === next.field);
  const before = at >= 0 ? changes[at].before : nowValue(base, next.field as EditField);
  // MPR-FR-GKOL: a field whose new value equals the value before leaves the row.
  const same =
    before !== undefined &&
    (next.field === "milestone" || next.field === "parent"
      ? (numberOf(before) !== null && numberOf(before) === numberOf(next.after)) ||
        ((before === null || before === undefined) && next.after === null)
      : sameJson(before ?? null, next.after ?? null));
  const kept = { ...next, before: before ?? null };
  if (same) {
    if (at >= 0) changes.splice(at, 1);
    return;
  }
  if (at >= 0) changes[at] = kept;
  else changes.push(kept);
}

/**
 * MPV-FR-EDDV: the row as it would be after the draft: the field changes,
 * and the operation, the badge, and the blocked state that follow from them.
 * `base` is the issue as it is now, read for a changed issue.
 */
export function effectiveRow(row: MapPlanRow, draft: RowEdits | undefined, base: GithubPlanIssueDetail | null): MapPlanRow {
  const edits = normalizeDraft(row, draft, base);
  if (Object.keys(edits).length === 0) return row;
  if (row.kind === "new_draft") {
    return {
      ...row,
      fields: { ...row.fields, name: edits.name ?? row.fields.name, body: edits.prompt ?? row.fields.body },
    };
  }
  if (row.kind === "create_issue") {
    const f = { ...row.fields };
    if (edits.title !== undefined) f.title = edits.title;
    if (edits.body !== undefined) f.body = edits.body === "" ? undefined : edits.body;
    if (edits.type !== undefined) f.type = edits.type ?? undefined;
    if (edits.milestone !== undefined) {
      f.milestone = edits.milestone ?? undefined;
      delete f.milestoneRow;
    }
    if (edits.parent !== undefined) f.parent = edits.parent ?? undefined;
    if (edits.labels !== undefined) f.labels = edits.labels;
    return { ...row, fields: f };
  }
  if (row.kind !== "modify_issue") return row;
  const changes = row.fields.changes.map((c) => ({ ...c }));
  if (edits.title !== undefined) setChange(changes, { field: "title", before: null, after: edits.title }, base);
  if (edits.body !== undefined) setChange(changes, { field: "body", before: null, after: edits.body }, base);
  if (edits.type !== undefined) setChange(changes, { field: "type", before: null, after: edits.type }, base);
  if (edits.milestone !== undefined) setChange(changes, { field: "milestone", before: null, after: edits.milestone }, base);
  if (edits.parent !== undefined) setChange(changes, { field: "parent", before: null, after: edits.parent }, base);
  if (edits.status !== undefined) setChange(changes, { field: "status", before: null, after: edits.status }, base);
  if (edits.labelsAdd !== undefined || edits.labelsRemove !== undefined) {
    const held = changes.find((c) => c.field === "labels");
    const added = edits.labelsAdd ?? held?.added ?? [];
    const removed = edits.labelsRemove ?? held?.removed ?? [];
    const rest = changes.filter((c) => c.field !== "labels");
    changes.length = 0;
    changes.push(...rest);
    if (added.length > 0 || removed.length > 0) changes.push({ field: "labels", before: null, after: null, added, removed });
  }
  if (edits.close !== undefined) {
    const rest = changes.filter((c) => c.field !== "close");
    changes.length = 0;
    changes.push(...rest);
    if (edits.close !== "none") {
      changes.push({ field: "close", before: "open", after: "closed", reason: edits.close });
    }
  }
  return { ...row, fields: { ...row.fields, changes } };
}

/** The key of the row that a row names as its parent, or null. */
function parentKeyOf(row: MapPlanRow): string | null {
  if (row.kind === "create_issue") {
    const p = row.fields.parent;
    return p && "row" in p ? p.row : null;
  }
  // MPR-FR-SDHR: a change of a package waits for the row that makes its feature.
  if (row.kind === "new_draft") return row.fields.parentRow ?? null;
  const after = changeOf(row, "parent")?.after;
  return after && typeof after === "object" && "row" in after ? String((after as { row: unknown }).row) : null;
}

/** The key of the milestone row that a row names, or null. */
function milestoneKeyOf(row: MapPlanRow): string | null {
  if (row.kind === "create_issue") return row.fields.milestoneRow ?? null;
  const after = changeOf(row, "milestone")?.after;
  return after && typeof after === "object" && "row" in after ? String((after as { row: unknown }).row) : null;
}

/** MPV-FR-EDDV: the block of each waiting row, from the rows as they would be. The parent decides first. */
export function recomputeBlocks(rows: MapPlanRow[]): MapPlanRow[] {
  return rows.map((row) => {
    if (row.state !== "waiting") return row.blockedBy === null ? row : { ...row, blockedBy: null };
    const block = (key: string | null, on: "parent" | "milestone"): MapPlanBlock | null => {
      const named = key === null ? undefined : rows.find((r) => r.key === key);
      return named && named.state !== "accepted"
        ? { rowKey: named.key, reason: named.state as MapPlanBlock["reason"], on }
        : null;
    };
    const blockedBy = block(parentKeyOf(row), "parent") ?? block(milestoneKeyOf(row), "milestone");
    return sameJson(blockedBy, row.blockedBy) ? row : { ...row, blockedBy };
  });
}

/** MPV-FR-EDDV: the proposal as it would be after the draft edits of its rows. */
export function effectiveProposal(
  proposal: MapPlanProposal,
  draftOf: (rowKey: string) => RowEdits | undefined,
  baseOf: (rowKey: string) => GithubPlanIssueDetail | null,
): MapPlanProposal {
  const rows = proposal.rows.map((row) => effectiveRow(row, draftOf(row.key), baseOf(row.key)));
  if (rows.every((row, i) => row === proposal.rows[i])) return proposal;
  return { ...proposal, rows: recomputeBlocks(rows) };
}

/** MPV-FR-EDAC: the edits that go with an accept, or null where the draft holds no edit. */
export function acceptEdits(row: MapPlanRow, draft: RowEdits | undefined, base: GithubPlanIssueDetail | null): RowEdits | null {
  const edits = normalizeDraft(row, draft, base);
  return Object.keys(edits).length > 0 ? edits : null;
}

/** MPV-FR-NCHG: whether a changed issue has no field left. */
export function hasNoChange(row: MapPlanRow): boolean {
  return row.kind === "modify_issue" && row.fields.changes.length === 0;
}

/**
 * MPV-FR-FLED / MPV-FR-EDDV: the labels that a changed issue shows after the
 * edits: the labels to add and to remove, as one pair.
 */
export function labelPair(row: MapPlanRow): { add: string[]; remove: string[] } {
  const change = changeOf(row, "labels");
  return { add: change?.added ?? [], remove: change?.removed ?? [] };
}
