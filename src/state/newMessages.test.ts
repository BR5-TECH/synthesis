/** The new messages of the Dashboard conversation (`DSH-dashboard.md`). */
import { expect, it } from "vitest";

import type { Comment } from "../types";
import { newMessages } from "./newMessages";

const by = (kind: "human" | "agent", id: string, hour: number, body = "", agentId = "g") =>
  ({ id, body, createdAt: `2026-12-26T${String(hour).padStart(2, "0")}:00:00Z`, author: { kind, agentId } }) as unknown as Comment;
const EVENT = "An event of the Factory started this turn.\n\n- t1 merged.";
const seen = "2026-12-26T02:00:00Z";

it.each<[string, Comment[], string | null, string | null, number]>([
  ["before the first visit nothing is new", [by("agent", "a", 9)], null, null, 0],
  ["the messages after the last one that was shown", [by("agent", "a", 1), by("agent", "b", 3), by("agent", "c", 4)], seen, "b", 2],
  ["a message of the author is not new, and it reads what stands before it", [by("agent", "a", 3), by("human", "b", 4)], seen, null, 0],
  ["the message after an own one", [by("human", "a", 3), by("agent", "b", 4)], seen, "b", 1],
  ["a line for the agent alone is not new", [by("agent", "a", 3, "The author decided on a card of this conversation. It is done.", "synthesis")], seen, null, 0],
  ["an event is not new", [by("agent", "a", 3, EVENT, "synthesis"), by("agent", "b", 4)], seen, "b", 1],
])("DSH-FR-LKHX: %s", (_name, comments, readAt, from, count) => {
  expect(newMessages(comments, readAt)).toEqual(from === null ? null : { from, count });
});
