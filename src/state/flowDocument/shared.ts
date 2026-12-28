/** Small helpers that the edit operations share. */

import type { FlowDocument, FlowItem, FlowItemKind } from "./types";

/** The characters of a new id. `0`, `1`, `l`, and `o` read like each other. */
const ID_CHARS = "abcdefghijkmnpqrstuvwxyz23456789";
const ID_LENGTH = 6;

/**
 * FGV-FR-ZOTK: make an id with `prefix` and six random characters that `taken`
 * does not hold. Two people who work at the same time so give no id twice.
 */
export function mintId(prefix: string, taken: ReadonlySet<string>): string {
  for (;;) {
    const random = crypto.getRandomValues(new Uint8Array(ID_LENGTH));
    const id = `${prefix}-${Array.from(random, (b) => ID_CHARS[b % ID_CHARS.length]).join("")}`;
    if (!taken.has(id)) return id;
  }
}

/** The id prefix of each kind, as in the FGV-FR-01 example. */
export const ITEM_ID_PREFIX: Readonly<Record<FlowItemKind, string>> = {
  milestone: "m",
  epic: "ep",
  feature: "f",
  task: "t",
  defect: "x",
};

/**
 * Replace one item with what `patch` returns. Gives back `doc` itself when the
 * item is not there or the patch returns the same object.
 */
export function patchItem(
  doc: FlowDocument,
  id: string,
  patch: (item: FlowItem) => FlowItem,
): FlowDocument {
  let changed = false;
  const items = doc.items.map((i) => {
    if (i.id !== id) return i;
    const next = patch(i);
    if (next !== i) changed = true;
    return next;
  });
  return changed ? { ...doc, items } : doc;
}

/** A copy of `item` without the named fields. */
export function without<K extends keyof FlowItem>(
  item: FlowItem,
  ...keys: K[]
): FlowItem {
  const out: Partial<FlowItem> = { ...item };
  for (const k of keys) delete out[k];
  return out as FlowItem;
}
