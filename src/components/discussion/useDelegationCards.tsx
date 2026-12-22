/**
 * Where the delegation cards stand in a message list (`DLC-delegation-card.md`
 * DLC-FR-XHEC): before the first comment that is later than the record, and
 * after the last comment where none is.
 */
import { useMemo, useState, type ReactNode } from "react";

import { useDelegations } from "../../hooks/useDelegations";
import type { Comment, Delegation } from "../../types";
import { CLOSED_VIEW, DelegationCard, type CardView } from "./DelegationCard";

export function placeDelegations(
  comments: readonly Pick<Comment, "createdAt">[],
  records: readonly Delegation[],
  visibleFrom: number,
): { before: ReadonlyMap<number, Delegation[]>; after: Delegation[] } {
  const before = new Map<number, Delegation[]>();
  const after: Delegation[] = [];
  for (const record of records) {
    const created = Date.parse(record.createdAt);
    const later = comments.findIndex((c) => Date.parse(c.createdAt) > created);
    if (later < 0) {
      after.push(record);
      continue;
    }
    // A card whose place is in the folded head stands at the first comment
    // that shows.
    const at = Math.max(later, visibleFrom);
    before.set(at, [...(before.get(at) ?? []), record]);
  }
  return { before, after };
}

/** The cards of one discussion, by the place each takes. */
export function useDelegationCards(
  discussionId: string,
  comments: readonly Comment[],
  visibleFrom: number,
) {
  const records = useDelegations(discussionId);
  const [views, setViews] = useState<ReadonlyMap<string, CardView>>(new Map());
  const placed = useMemo(
    () => placeDelegations(comments, records, visibleFrom),
    [comments, records, visibleFrom],
  );
  const cards = (list: readonly Delegation[] | undefined): ReactNode =>
    list?.length
      ? list.map((record) => (
          <DelegationCard
            key={record.id}
            record={record}
            view={views.get(record.id) ?? CLOSED_VIEW}
            onView={(change) =>
              setViews((held) =>
                new Map(held).set(record.id, change(held.get(record.id) ?? CLOSED_VIEW)),
              )
            }
          />
        ))
      : null;
  return {
    before: (index: number) => cards(placed.before.get(index)),
    after: cards(placed.after),
  };
}
