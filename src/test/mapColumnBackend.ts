/**
 * The backend of the Map Discussion column, as the column tests mock it at
 * `invoke` (`SMP-specification-map.md` SMP-FR-WYZA .. SMP-FR-BOBB). Each test
 * file keeps its own `vi.mock` of `@tauri-apps/api/core` and gives its mock
 * here, so the threads and the calls are the test's own.
 */
import type { Mock } from "vitest";

import { sameMapNode } from "../state/specMap/discussion";
import type { Discussion, MapNodeRef } from "../types";
import { CONTEXT_ESTIMATE, otherCommand } from "./invokeMocks";
import { HUMAN, createRow, mapComment, mapThread, proposal } from "./mapPlanFixtures";
import { expectBackendOrigin } from "./origins";

export interface MapBackend {
  threads: Discussion[];
  calls: { cmd: string; args: unknown }[];
}

function nodeOf(args: unknown): MapNodeRef | null {
  return (args as { mapNode?: MapNodeRef | null }).mapNode ?? null;
}

/** MPR-FR-MYLA: the open thread of the node with the latest `updatedAt`. */
function latestOpen(threads: Discussion[], node: MapNodeRef | null): Discussion | null {
  const open = threads.filter((t) => !t.resolved && sameMapNode(t.mapNode ?? null, node));
  return [...open].sort((a, b) => a.updatedAt.localeCompare(b.updatedAt)).pop() ?? null;
}

/**
 * Answer the commands of the column from `b`. A command that the column does
 * not send is refused, and the background commands of the app are answered.
 */
export function wireMapBackend(invokeMock: Mock, b: MapBackend): void {
  invokeMock.mockImplementation((cmd: string, args: unknown) => {
    b.calls.push({ cmd, args });
    switch (cmd) {
      case "list_map_discussions":
        return Promise.resolve([...b.threads]);
      case "find_map_discussion":
        return Promise.resolve(latestOpen(b.threads, nodeOf(args)));
      case "open_map_discussion": {
        // MPR-FR-MAXH: each opening is a new thread.
        const a = args as { body: string; attachments: unknown[] };
        const made = mapThread(`t${b.threads.length + 1}`, [], nodeOf(args));
        made.comments = [
          mapComment(`${made.id}-c0`, HUMAN, a.body, { attachments: a.attachments as never }),
        ];
        b.threads.push(made);
        return Promise.resolve(made);
      }
      case "add_comment": {
        const a = args as { discussionId: string; body: string; attachments: unknown[] };
        const thread = b.threads.find((t) => t.id === a.discussionId) as Discussion;
        thread.comments = [
          ...thread.comments,
          mapComment(`${thread.id}-c${thread.comments.length}`, HUMAN, a.body, {
            attachments: a.attachments as never,
          }),
        ];
        return Promise.resolve(thread);
      }
      case "set_discussion_resolution": {
        const a = args as { discussionId: string; resolved: boolean };
        const at = b.threads.findIndex((t) => t.id === a.discussionId);
        b.threads[at] = { ...b.threads[at], resolved: a.resolved };
        return Promise.resolve(b.threads[at]);
      }
      case "list_project_agents":
        return Promise.resolve([{ agent: { id: "a1", nickname: "arch" }, availability: "ready" }]);
      case "resolve_comment_author_identity":
        return Promise.resolve(HUMAN);
      case "get_active_ai_api_catalog":
        return Promise.resolve({ resolution: "none_configured", catalog: null });
      case "estimate_discussion_context":
        return Promise.resolve(CONTEXT_ESTIMATE);
      case "list_ai_api_catalogs":
      case "list_agent_turns":
        return Promise.resolve([]);
      case "list_map_plan_proposals":
        return Promise.resolve([proposal([createRow("r1", "Payout schedule")])]);
      case "dispatch_agent_turn":
        return Promise.resolve({
          id: "turn-1",
          agentId: "a1",
          nickname: "arch",
          origin: expectBackendOrigin((args as { origin: unknown }).origin),
          triggerCommentId: "c1",
          state: "running",
          failure: null,
          startedAt: "2026-01-01T00:00:00Z",
          endedAt: null,
        });
      default:
        return otherCommand(cmd);
    }
  });
}

/** A backend that holds `threads`, wired into `invokeMock`. */
export function mapBackend(invokeMock: Mock, threads: Discussion[] = []): MapBackend {
  const b: MapBackend = { threads, calls: [] };
  wireMapBackend(invokeMock, b);
  return b;
}

/** The arguments of each call of `cmd`, in order. */
export const callsOf = (b: MapBackend, cmd: string): unknown[] =>
  b.calls.filter((c) => c.cmd === cmd).map((c) => c.args);
