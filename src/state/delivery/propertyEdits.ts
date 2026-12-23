/**
 * The edits of one property of a GitHub plan item
 * (`MIV-map-issue-view.md` MIV-FR-UBZD .. MIV-FR-QJDF, MDL-FR-YSCU): which
 * property an edit is of, the value that the author saw (GDP-FR-GBDF), and the
 * tracker facts to show while the edit is on its way. Pure.
 */
import type { GithubDeliveryEdit, TrackerFacts } from "../../types/delivery";
import { findItem, type FlowDocument } from "../flowDocument";

/** The properties whose edits have a save state of their own. */
export type PropertyField =
  | "status"
  | "assignees"
  | "labels"
  | "milestone"
  | "kind"
  | "blockedBy"
  | "references"
  | "title"
  | "description"
  | "due"
  | "draft"
  | "footprint";

/** The state of the last edit of one property. */
export type PropertyState =
  | { phase: "saving" }
  /** `nonce` tells two saves apart, so each one shows `saved` for its time. */
  | {
      phase: "saved";
      nonce: number;
      /** MIV-FR-KRIW: what the save did not do. It stays until the next change. */
      notice?: string;
    }
  | { phase: "failed"; message: string }
  /** MIV-FR-QJDF: the token cannot write to the tracker. */
  | { phase: "forbidden" }
  /** MIV-FR-EVBM: the value of the tracker, and the value that the author chose. */
  | { phase: "conflict"; current: string | null; wanted: string | null };

export interface PropertyRef {
  itemId: string;
  field: PropertyField;
}

export const propertyKey = ({ itemId, field }: PropertyRef): string => `${itemId}:${field}`;

/** GDP-FR-GBDF: `null` for an empty field and for an edit of a set. */
export interface SeenValue {
  value: string | null;
}

/** The properties that hold a set: two changes of one do not replace each other. */
export const SET_FIELDS: ReadonlySet<PropertyField> = new Set(["assignees", "labels", "blockedBy"]);

/** What an edit of a set touches: the names, or the two ends of an edge. In lowercase. */
export function membersOf(edit: GithubDeliveryEdit): string[] {
  switch (edit.kind) {
    case "set_assignees":
    case "set_labels":
      return [...edit.add, ...edit.remove].map((n) => n.toLowerCase());
    case "create_label":
      return [edit.name.toLowerCase()];
    case "add_edge":
    case "remove_edge":
      return [`${edit.from}>${edit.to}`];
    default:
      return [];
  }
}

export const FIELD_WORDS: Readonly<Record<PropertyField, string>> = {
  status: "status",
  assignees: "assignees",
  labels: "labels",
  milestone: "milestone",
  kind: "kind",
  blockedBy: "blockers",
  references: "references",
  title: "title",
  description: "description",
  due: "due date",
  draft: "change",
  footprint: "footprint",
};

/** GDP-FR-YBHD: the properties that this machine keeps, and not GitHub. */
export const LOCAL_FIELDS: ReadonlySet<PropertyField> = new Set(["references", "draft", "footprint"]);

/** The property an edit is of, or null for an edit of the plan's structure. */
export function propertyOf(edit: GithubDeliveryEdit): PropertyRef | null {
  switch (edit.kind) {
    case "set_status":
      return { itemId: edit.itemId, field: "status" };
    case "set_assignees":
      return { itemId: edit.itemId, field: "assignees" };
    case "set_labels":
    case "create_label":
      return { itemId: edit.itemId, field: "labels" };
    case "set_milestone":
      return { itemId: edit.itemId, field: "milestone" };
    case "set_kind":
      return { itemId: edit.itemId, field: "kind" };
    case "add_edge":
    case "remove_edge":
      return edit.type === "blocks" ? { itemId: edit.to, field: "blockedBy" } : null;
    case "set_references":
      return { itemId: edit.itemId, field: "references" };
    case "rename":
      return { itemId: edit.itemId, field: "title" };
    case "set_description":
      return { itemId: edit.itemId, field: "description" };
    case "set_due":
      return { itemId: edit.itemId, field: "due" };
    case "link_draft":
    case "unlink_draft":
      return { itemId: edit.itemId, field: "draft" };
    case "set_footprint":
      return { itemId: edit.itemId, field: "footprint" };
    default:
      return null;
  }
}

/** The value of the field of `edit` that the author sees now, or undefined where the edit names none. */
export function seenOf(
  edit: GithubDeliveryEdit,
  doc: FlowDocument | null,
  facts: TrackerFacts | undefined,
): SeenValue | undefined {
  const item = "itemId" in edit && doc ? findItem(doc, edit.itemId) : undefined;
  switch (edit.kind) {
    case "set_status":
      return { value: facts?.status ?? null };
    case "set_milestone":
      return { value: facts?.milestoneItemId ?? null };
    case "set_kind":
      return { value: item?.kind ?? null };
    case "rename":
      return { value: item?.name ?? null };
    case "set_description":
      return { value: item?.description ?? null };
    case "set_due":
      return { value: item?.due ?? null };
    case "set_assignees":
    case "set_labels":
    case "create_label":
      return { value: null };
    case "add_edge":
    case "remove_edge":
      return edit.type === "blocks" ? { value: null } : undefined;
    default:
      return undefined;
  }
}

/** The value that `edit` sets, as a conflict names it. */
export function wantedOf(edit: GithubDeliveryEdit): string | null {
  switch (edit.kind) {
    case "set_status":
      return edit.status;
    case "set_milestone":
      return edit.milestoneId;
    case "set_kind":
      return edit.itemKind;
    case "rename":
      return edit.name;
    case "set_description":
      return edit.description;
    case "set_due":
      return edit.due;
    default:
      return null;
  }
}

const sameName = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** `list` without `remove` and with `add`, each name once, without case. */
export function changedSet(list: readonly string[], add: readonly string[], remove: readonly string[]): string[] {
  const kept = list.filter((n) => !remove.some((r) => sameName(r, n)));
  return [...kept, ...add.filter((n) => !kept.some((k) => sameName(k, n)))];
}

/** MIV-FR-UBZD: the facts with `edit` applied, or the same facts where it changes none. */
export function patchedFacts(facts: TrackerFacts, edit: GithubDeliveryEdit): TrackerFacts {
  if (!("itemId" in edit) || edit.itemId !== facts.itemId) return facts;
  switch (edit.kind) {
    case "set_status":
      return { ...facts, status: edit.status };
    case "set_milestone":
      return { ...facts, milestoneItemId: edit.milestoneId };
    case "set_assignees":
      return { ...facts, assignees: changedSet(facts.assignees ?? [], edit.add, edit.remove) };
    case "set_labels":
      return { ...facts, labels: changedSet(facts.labels ?? [], edit.add, edit.remove) };
    case "create_label":
      return { ...facts, labels: changedSet(facts.labels ?? [], [edit.name], []) };
    default:
      return facts;
  }
}
