import type { AgentTurn } from "../types/agentConversations";

type Ordered = Pick<AgentTurn, "id" | "startedAt">;

/**
 * CTA-FR-ESAQ: the id of the turn that follows `turnId` in `turns`, or null.
 * A caller reads it before a stop removes the turn, so a restore can put the
 * turn back before the same neighbour.
 */
export function followerOf(turns: readonly Ordered[], turnId: string): string | null {
  const at = turns.findIndex((t) => t.id === turnId);
  return at < 0 ? null : (turns[at + 1]?.id ?? null);
}

/**
 * CTA-FR-ESAQ: `turns` with `turn` put back at the place where it stood, after
 * a failed stop removed it. The turn goes before `follower`, the turn that
 * followed it at the removal, where that turn is still in the list. Otherwise
 * the place comes from the start times, as the turns were added in the order
 * they started: the turn goes before the first turn that started after it.
 * Start times have whole seconds, so two turns can share one, and only the
 * follower can tell them apart. A turn already in the list changes nothing.
 */
export function withTurnRestored<T extends Ordered>(
  turns: readonly T[],
  turn: T,
  follower: string | null = null,
): T[] {
  if (turns.some((t) => t.id === turn.id)) return turns as T[];
  let at = follower === null ? -1 : turns.findIndex((t) => t.id === follower);
  if (at < 0) at = turns.findIndex((t) => t.startedAt > turn.startedAt);
  if (at < 0) return [...turns, turn];
  return [...turns.slice(0, at), turn, ...turns.slice(at)];
}
