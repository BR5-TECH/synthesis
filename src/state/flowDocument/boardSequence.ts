/**
 * MIV-FR-HIHD: the order of the map, in which **Previous item** and **Next
 * item** of the issue view step through the plan.
 */
import { boardOrders, type BoardHolder } from "./boardLayout";
import { milestoneOrder } from "./milestoneOrder";
import type { FlowDocument, StoredLayout } from "./types";

/**
 * Each milestone column with its stack, then the **No milestone** column. The
 * items of a group follow the group. `left` names the items that are not in
 * the order: what the status filter hides, and the ghost cards. An item under
 * a hidden group keeps its place.
 */
export function boardSequence(
  doc: FlowDocument,
  stored: StoredLayout,
  left: (itemId: string) => boolean,
): string[] {
  const orders = boardOrders(doc, stored);
  const out: string[] = [];
  const seen = new Set<string>();
  const stack = (holder: BoardHolder) => {
    for (const id of orders.get(holder) ?? []) add(id);
  };
  const add = (id: string) => {
    if (seen.has(id)) return;
    seen.add(id);
    if (!left(id)) out.push(id);
    stack(id);
  };
  for (const milestone of milestoneOrder(doc)) add(milestone.id);
  stack(null);
  return out;
}
